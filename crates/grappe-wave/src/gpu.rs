//! Le calcul sur carte graphique, dédiée ou intégrée au processeur. Les étapes sont dans
//! `gpu.wgsl`.

use crate::cube::{DIAGONAL, STRAIGHT};
use crate::dispersion::COURANT_SQ;
use crate::plan::{Decay, Job, Readings, BLOCK, CANCELLED, EVERY};
use bytemuck::{Pod, Zeroable};
use num_complex::Complex;
use wgpu::util::DeviceExt;
use wgpu::{BufferUsages, ErrorFilter};

/// Au-delà, même une bonne carte y passerait des minutes.
const MAX_NODES: u64 = 30_000_000;
/// Points par groupe, comme dans `gpu.wgsl`.
const GROUP: u32 = 64;
const MAX_GROUPS: u32 = 65_535;

pub struct Card {
    adapter: wgpu::Adapter,
}

/// La carte à utiliser. Une carte simulée par le processeur serait plus lente que `cpu`.
pub fn card() -> Result<Card, String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let options = wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() };
    let adapter = pollster::block_on(instance.request_adapter(&options)).map_err(|_| "aucune carte graphique utilisable")?;
    let simulated = adapter.get_info().device_type == wgpu::DeviceType::Cpu;
    let computes = adapter.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS);
    if simulated || !computes {
        return Err("aucune carte graphique utilisable".into());
    }
    Ok(Card { adapter })
}

/// Comme `Plan` dans `gpu.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Plan {
    size: [u32; 3],
    closed: u32,
    straight: f32,
    diagonal: f32,
    courant: f32,
    specials: u32,
    starts: [u32; 3],
    edges: u32,
    gain: [f32; 3],
    sources: u32,
    keep: [f32; 3],
    signal_steps: u32,
    receivers: u32,
    lines: u32,
    probes: u32,
    every: u32,
}

/// Une étape : son programme, ses données, et combien de groupes lancer.
struct Stage {
    pipeline: wgpu::ComputePipeline,
    data: wgpu::BindGroup,
    groups: [u32; 3],
}

fn list(len: usize) -> [u32; 3] {
    let groups = (len as u32).div_ceil(GROUP);
    [groups.min(MAX_GROUPS), groups.div_ceil(MAX_GROUPS), 1]
}

impl Card {
    pub fn name(&self) -> String {
        self.adapter.get_info().name
    }

    pub fn max_nodes(&self) -> usize {
        let limits = self.adapter.limits();
        (limits.max_buffer_size.min(limits.max_storage_buffer_binding_size) / 4).min(MAX_NODES) as usize
    }

    pub fn run(&self, job: &Job, goes_on: &(dyn Fn() -> bool + Sync)) -> Result<Readings, String> {
        let limits = self.adapter.limits();
        let most = limits.max_buffer_size.min(limits.max_storage_buffer_binding_size);
        let asked = wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() };
        let (device, queue) = pollster::block_on(self.adapter.request_device(&asked)).map_err(|e| e.to_string())?;
        // Sans cela, une erreur du pilote arrêterait l'application.
        device.on_uncaptured_error(std::sync::Arc::new(|_| {}));
        let scopes = [ErrorFilter::OutOfMemory, ErrorFilter::Validation, ErrorFilter::Internal].map(|f| device.push_error_scope(f));

        let probes = job.probes();
        let strides = job.grid.size.map(|v| v as u32);
        let plan = Plan {
            size: strides,
            closed: job.layer.closed.into(),
            straight: COURANT_SQ as f32 * STRAIGHT,
            diagonal: COURANT_SQ as f32 * DIAGONAL,
            courant: COURANT_SQ as f32,
            specials: job.specials.len() as u32,
            starts: job.layer.starts.map(|v| v as u32),
            edges: job.layer.nodes.len() as u32,
            gain: job.poles.map(|p| p.gain),
            sources: job.inject.len() as u32,
            keep: job.poles.map(|p| p.keep),
            signal_steps: job.signal_steps as u32,
            receivers: job.receivers.len() as u32,
            lines: job.angles.len() as u32,
            probes: probes.len() as u32,
            every: EVERY as u32,
        };
        let nodes = job.grid.size.iter().product::<usize>();
        let turns: Vec<[f32; 2]> = (1..=job.max_steps / EVERY)
            .flat_map(|n| job.angles.iter().map(move |a| (a * (n * EVERY) as f64).sin_cos()).map(|(s, c)| [c as f32, -s as f32]))
            .collect();
        let special: Vec<u32> = job.specials.iter().map(|s| s.node).collect();
        let links: Vec<f32> = job.specials.iter().flat_map(|s| s.links).collect();
        let sums = job.receivers.len() * job.angles.len();
        let read_back = (sums * 8) as u64;

        let empty = |floats: usize| {
            let size = (floats.max(4) * 4) as u64;
            (size <= most).then(|| device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC, mapped_at_creation: false }))
        };
        let full = |bytes: &[u8], usage| {
            // Une liste vide n'a pas de tampon.
            let contents = if bytes.is_empty() { &[0u8; 16] } else { bytes };
            (contents.len() as u64 <= most).then(|| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage }))
        };
        let given = |bytes: &[u8]| full(bytes, BufferUsages::STORAGE);
        let buffers: Option<Vec<wgpu::Buffer>> = [
            full(bytemuck::bytes_of(&plan), BufferUsages::UNIFORM),
            empty(nodes),
            empty(nodes),
            given(bytemuck::cast_slice(&special)),
            given(bytemuck::cast_slice(&links)),
            empty(5 * special.len()),
            given(bytemuck::cast_slice(&job.losses)),
            given(bytemuck::cast_slice(&job.layer.brake)),
            given(bytemuck::cast_slice(&job.layer.nodes)),
            empty(8 * job.layer.nodes.len()),
            empty(4),
            given(bytemuck::cast_slice(&job.inject)),
            given(bytemuck::cast_slice(&job.signals)),
            given(bytemuck::cast_slice(&job.receivers)),
            given(bytemuck::cast_slice(&turns)),
            empty(2 * sums),
            given(bytemuck::cast_slice(&probes)),
            empty(probes.len()),
        ]
        .into_iter()
        .collect();
        let buffers = buffers.ok_or("scène trop grande pour cette carte graphique")?;
        let landing = |size| device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ, mapped_at_creation: false });
        let heard_bytes = (probes.len() * 4) as u64;
        let (heard, result) = (landing(heard_bytes), landing(read_back));

        let module = device.create_shader_module(wgpu::include_wgsl!("gpu.wgsl"));
        let stage = |entry: &str, groups: [u32; 3], used: &[u32]| {
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            });
            let entries: Vec<_> = used.iter().map(|b| wgpu::BindGroupEntry { binding: *b, resource: buffers[*b as usize].as_entire_binding() }).collect();
            let data = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &entries });
            Stage { pipeline, data, groups }
        };
        let whole = [(strides[0] - 2).div_ceil(GROUP), strides[1] - 2, strides[2] - 2];
        let specials = list(special.len());
        let steps = [
            stage("walls", specials, &[0, 1, 2, 3, 4, 5]),
            stage("air", whole, &[0, 1, 2]),
            stage("walls_end", specials, &[0, 2, 3, 5]),
            stage("edges", list(job.layer.nodes.len()), &[0, 1, 2, 7, 8, 9]),
            stage("absorb", specials, &[0, 2, 3, 5, 6]),
            stage("play", list(job.inject.len()), &[0, 2, 10, 11, 12]),
            stage("advance", whole, &[0, 1, 2]),
            stage("tick", [1, 1, 1], &[10]),
        ];
        let listen = stage("listen", list(job.receivers.len()), &[0, 1, 10, 13, 14, 15]);
        let probe = stage("probe", list(probes.len()), &[0, 1, 16, 17]);
        for scope in scopes.into_iter().rev() {
            if let Some(e) = pollster::block_on(scope.pop()) {
                return Err(e.to_string());
            }
        }

        let fetch = |buffer: &wgpu::Buffer| -> Result<Vec<u8>, String> {
            let (tell, told) = std::sync::mpsc::channel();
            buffer.map_async(wgpu::MapMode::Read, .., move |r| drop(tell.send(r)));
            device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
            told.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
            let bytes = buffer.get_mapped_range(..).map_err(|e| e.to_string())?.to_vec();
            buffer.unmap();
            Ok(bytes)
        };
        let mut decay = Decay::default();
        let mut done = 0;
        loop {
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                let mut go = |s: &Stage| {
                    if s.groups[0] > 0 {
                        pass.set_pipeline(&s.pipeline);
                        pass.set_bind_group(0, &s.data, &[]);
                        pass.dispatch_workgroups(s.groups[0], s.groups[1], s.groups[2]);
                    }
                };
                for step in 1..=BLOCK {
                    steps.iter().for_each(&mut go);
                    if step % EVERY == 0 {
                        go(&listen);
                    }
                }
                go(&probe);
            }
            encoder.copy_buffer_to_buffer(&buffers[17], 0, &heard, 0, heard_bytes);
            queue.submit([encoder.finish()]);
            done += BLOCK;
            let now = fetch(&heard)?;
            if !goes_on() {
                return Err(CANCELLED.into());
            }
            if decay.done(&bytemuck::pod_collect_to_vec::<u8, f32>(&now), done, job) {
                break;
            }
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&buffers[15], 0, &result, 0, read_back);
        queue.submit([encoder.finish()]);
        let bytes = fetch(&result)?;
        let sums: Vec<Complex<f32>> = bytemuck::pod_collect_to_vec::<u8, [f32; 2]>(&bytes).iter().map(|[re, im]| Complex::new(*re, *im)).collect();
        if sums.iter().any(|v| !v.is_finite()) {
            return Err("la carte graphique a rendu un résultat invalide".into());
        }
        Ok((sums, done))
    }
}
