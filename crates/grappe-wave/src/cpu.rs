//! Le calcul sur processeur, une tranche horizontale de la grille par tâche.

use crate::cube::{DIAGONAL, STRAIGHT};
use crate::dispersion::COURANT_SQ;
use crate::loss::POLES;
use crate::plan::{Decay, Job, Readings, BLOCK, CANCELLED, EVERY};
use num_complex::Complex;
use rayon::prelude::*;
use std::ops::Range;

/// Au-delà, il faudrait des minutes.
pub const MAX_NODES: usize = 12_000_000;

/// Ajouté puis retiré : efface les valeurs infimes qui précèdent l'onde, très lentes à calculer
/// sur certains processeurs.
const DUST: f32 = 1e-15;

/// La mémoire d'un point près d'une paroi.
#[derive(Clone, Copy, Default)]
struct State {
    before: f32,
    next: f32,
    filters: [f32; POLES],
}

/// Où commence et finit chaque tranche dans une liste triée de points.
fn slabs(nodes: impl Fn(usize) -> u32, len: usize, area: usize, count: usize) -> Vec<Range<usize>> {
    let indices: Vec<usize> = (0..len).collect();
    let at = |k: usize| indices.partition_point(|i| (nodes(*i) as usize) < k * area);
    (0..count).map(|k| at(k)..at(k + 1)).collect()
}

fn split<'a, T>(mut all: &'a mut [T], ranges: &[Range<usize>]) -> Vec<&'a mut [T]> {
    ranges
        .iter()
        .map(|r| {
            let (mine, rest) = std::mem::take(&mut all).split_at_mut(r.len());
            all = rest;
            mine
        })
        .collect()
}

/// L'air libre : chaque point d'une rangée suit ses 18 voisins.
fn row(d: &mut [f32], p: &[f32], start: usize, nx: usize, area: usize) {
    let n = d.len();
    let line = |offset: isize| &p[(start as isize + offset) as usize..][..n];
    let (y, z) = (nx as isize, area as isize);
    let c = line(0);
    let near = [1, -1, y, -y, z, -z].map(line);
    let far = [1 + y, -1 - y, 1 - y, y - 1, 1 + z, -1 - z, 1 - z, z - 1, y + z, -y - z, y - z, z - y].map(line);
    let (a, b) = (COURANT_SQ as f32 * STRAIGHT, COURANT_SQ as f32 * DIAGONAL);
    for i in 0..n {
        let s = near[0][i] + near[1][i] + near[2][i] + near[3][i] + near[4][i] + near[5][i];
        let e = far[0][i] + far[1][i] + far[2][i] + far[3][i] + far[4][i] + far[5][i] + far[6][i] + far[7][i] + far[8][i] + far[9][i] + far[10][i] + far[11][i];
        d[i] = (d[i] + a * s + b * e - (6.0 * a + 12.0 * b) * c[i] + DUST) - DUST;
    }
}

pub fn run(job: &Job, goes_on: &(dyn Fn() -> bool + Sync)) -> Result<Readings, String> {
    let grid = &job.grid;
    let [nx, ny, nz] = grid.size;
    let area = nx * ny;
    let strides = grid.strides();
    let courant = COURANT_SQ as f32;
    let (mut p, mut d) = (vec![0.0f32; area * nz], vec![0.0f32; area * nz]);
    let mut states = vec![State::default(); job.specials.len()];
    let mut memory = vec![[0.0f32; 8]; job.layer.nodes.len()];
    let special_slabs = slabs(|i| job.specials[i].node, job.specials.len(), area, nz);
    let layer_slabs = slabs(|i| job.layer.nodes[i], job.layer.nodes.len(), area, nz);
    let lines = job.angles.len();
    let mut out = vec![Complex::<f32>::default(); job.receivers.len() * lines];
    let (mut decay, probes) = (Decay::default(), job.probes());

    for step in 0..job.max_steps {
        {
            let p = &p[..];
            let parts = d.par_chunks_mut(area).zip(split(&mut states, &special_slabs)).zip(split(&mut memory, &layer_slabs)).enumerate();
            parts.filter(|(k, _)| (1..nz - 1).contains(k)).for_each(|(k, ((d, states), memory))| {
                let base = k * area;
                let specials = &job.specials[special_slabs[k].clone()];
                for (s, state) in specials.iter().zip(states.iter_mut()) {
                    let node = s.node as usize;
                    let pull: f32 = s.links.iter().zip(&strides).map(|(w, o)| w * (p[(node as isize + o) as usize] - p[node])).sum();
                    state.before = d[node - base];
                    state.next = state.before + courant * pull;
                }
                for j in (1..ny - 1).filter(|j| !job.silent[k * ny + j]) {
                    let start = j * nx + 1;
                    row(&mut d[start..start + nx - 2], p, base + start, nx, area);
                }
                for (s, state) in specials.iter().zip(states.iter()) {
                    d[s.node as usize - base] = state.next;
                }
                for (node, memory) in job.layer.nodes[layer_slabs[k].clone()].iter().zip(memory) {
                    let node = *node as usize;
                    d[node - base] = job.layer.step(p, node, grid.place(node), [1, nx, area], memory);
                }
                for ((s, state), loss) in specials.iter().zip(states).zip(&job.losses[special_slabs[k].clone()]) {
                    if loss.iter().all(|v| *v == 0.0) {
                        continue;
                    }
                    let node = s.node as usize - base;
                    let (mut drag, mut held) = (loss[0], 0.0);
                    for i in 0..POLES {
                        drag += loss[i + 1] * job.poles[i].gain;
                        held += loss[i + 1] * state.filters[i];
                    }
                    let drag = 0.5 * drag;
                    d[node] = (d[node] - drag * state.before - held) / (1.0 + drag);
                    let v = 0.5 * (d[node] + state.before);
                    for (m, pole) in state.filters.iter_mut().zip(&job.poles) {
                        let u = pole.gain * v + *m;
                        *m = pole.gain * (pole.keep * u - v);
                    }
                }
            });
        }
        if step < job.signal_steps {
            for (node, signal) in job.inject.iter().zip(job.signals.chunks(job.signal_steps)) {
                d[*node as usize] += signal[step];
            }
        }
        p.par_chunks_mut(area).zip(d.par_chunks(area)).for_each(|(p, d)| p.iter_mut().zip(d).for_each(|(p, d)| *p += d));
        let now = step + 1;
        if now % EVERY == 0 {
            let turns: Vec<Complex<f32>> = job.angles.iter().map(|a| Complex::from_polar(1.0, -(a * now as f64)).to_f32()).collect();
            out.par_chunks_mut(256 * lines).zip(job.receivers.par_chunks(256)).for_each(|(out, nodes)| {
                for (row, node) in out.chunks_mut(lines).zip(nodes) {
                    let v = p[*node as usize];
                    row.iter_mut().zip(&turns).for_each(|(sum, t)| *sum += t * v);
                }
            });
        }
        if now % BLOCK == 0 {
            if !goes_on() {
                return Err(CANCELLED.into());
            }
            let heard: Vec<f32> = probes.iter().map(|n| p[*n as usize]).collect();
            if decay.done(&heard, now, job) {
                return Ok((out, now));
            }
        }
    }
    Ok((out, job.max_steps))
}

trait Narrow {
    fn to_f32(self) -> Complex<f32>;
}

impl Narrow for Complex<f64> {
    fn to_f32(self) -> Complex<f32> {
        Complex::new(self.re as f32, self.im as f32)
    }
}
