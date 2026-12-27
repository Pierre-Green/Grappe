//! La carte son : jouer un signal sur une sortie et enregistrer le micro en même
//! temps, avec le retour de référence s'il est câblé.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig, SupportedStreamConfigRange};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const RATES: [u32; 4] = [44_100, 48_000, 88_200, 96_000];
/// Essais quand la carte perd un bloc.
const TRIES: usize = 3;
/// Attente au-delà de la durée prévue avant de déclarer la carte muette.
const PATIENCE: Duration = Duration::from_secs(4);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    id: String,
    name: String,
    inputs: u16,
    outputs: u16,
    /// Celles que l'entrée, ou à défaut la sortie, accepte.
    sample_rates_hz: Vec<u32>,
    default_input: bool,
    default_output: bool,
}

/// Voies comptées à partir de 0.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wiring {
    pub input_id: String,
    pub mic_channel: u16,
    /// Sortie de la carte ramenée sur une entrée.
    pub reference_channel: Option<u16>,
    pub output_id: String,
    pub output_channel: u16,
}

pub struct Take {
    pub mic: Vec<f32>,
    pub reference: Option<Vec<f32>>,
}

fn text(e: cpal::Error) -> String {
    format!("carte son : {e}")
}

pub fn devices() -> Result<Vec<AudioDevice>, String> {
    let host = cpal::default_host();
    let id = |d: Option<Device>| d.and_then(|d| d.id().ok()).map(|id| id.to_string());
    let (input, output) = (id(host.default_input_device()), id(host.default_output_device()));
    let read = |d: Device| {
        let inputs: Vec<_> = d.supported_input_configs().map(Iterator::collect).unwrap_or_default();
        let outputs: Vec<_> = d.supported_output_configs().map(Iterator::collect).unwrap_or_default();
        let widest = |c: &[SupportedStreamConfigRange]| c.iter().map(|c| c.channels()).max().unwrap_or(0);
        let rates = if inputs.is_empty() { &outputs } else { &inputs };
        let id = d.id().ok()?.to_string();
        Some(AudioDevice {
            name: d.description().ok()?.name().to_string(),
            inputs: widest(&inputs),
            outputs: widest(&outputs),
            sample_rates_hz: RATES.into_iter().filter(|r| rates.iter().any(|c| holds(c, *r))).collect(),
            default_input: input.as_ref() == Some(&id),
            default_output: output.as_ref() == Some(&id),
            id,
        })
    };
    let all = host.devices().map_err(text)?.filter_map(read);
    Ok(all.filter(|d| d.inputs + d.outputs > 0).collect())
}

fn holds(c: &SupportedStreamConfigRange, rate: u32) -> bool {
    (c.min_sample_rate()..=c.max_sample_rate()).contains(&rate)
}

fn find(id: &str) -> Result<Device, String> {
    let id = id.parse().map_err(|_| "carte son inconnue".to_string())?;
    cpal::default_host().device_by_id(&id).ok_or_else(|| "cette carte son n'est plus branchée".into())
}

/// Le premier format qui porte cette voie à cette fréquence.
fn config(
    all: impl Iterator<Item = SupportedStreamConfigRange>,
    channel: u16,
    rate: u32,
) -> Result<(StreamConfig, SampleFormat), String> {
    let known = |f| matches!(f, SampleFormat::F32 | SampleFormat::I32 | SampleFormat::I16);
    all.filter(|c| c.channels() > channel && holds(c, rate) && known(c.sample_format()))
        .max_by_key(|c| (c.sample_format() == SampleFormat::F32, c.sample_format() == SampleFormat::I32))
        .map(|c| (c.with_sample_rate(rate).config(), c.sample_format()))
        .ok_or_else(|| format!("la voie {} n'existe pas à {rate} Hz sur cette carte", channel + 1))
}

/// Ce que partagent les deux flux et celui qui attend.
#[derive(Default)]
struct Shared {
    /// Le départ est donné quand les deux flux tournent.
    go: AtomicBool,
    hearing: AtomicBool,
    playing: AtomicBool,
    fault: Mutex<Option<String>>,
}

fn fault(shared: &Arc<Shared>) -> impl FnMut(cpal::Error) + Send + 'static {
    let shared = shared.clone();
    move |e| {
        // Sans temps réel garanti, la prise reste bonne tant que rien ne saute.
        if e.kind() != cpal::ErrorKind::RealtimeDenied {
            shared.fault.lock().unwrap().get_or_insert_with(|| text(e));
        }
    }
}

fn play<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: StreamConfig,
    channel: u16,
    signal: Vec<f32>,
    shared: &Arc<Shared>,
) -> Result<Stream, cpal::Error> {
    let (channels, state, mut next) = (config.channels as usize, shared.clone(), 0);
    let fill = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        state.playing.store(true, Ordering::Relaxed);
        let going = state.go.load(Ordering::Acquire);
        for frame in data.chunks_mut(channels) {
            let v = if going { signal.get(next).copied().unwrap_or(0.0) } else { 0.0 };
            next += usize::from(going);
            frame.iter_mut().enumerate().for_each(|(c, out)| {
                *out = T::from_sample(if c == channel as usize { v } else { 0.0 });
            });
        }
    };
    device.build_output_stream(config, fill, fault(shared), None)
}

fn listen<T: SizedSample>(
    device: &Device,
    config: StreamConfig,
    channels: Vec<u16>,
    frames: usize,
    heard: &Arc<Mutex<Vec<Vec<f32>>>>,
    shared: &Arc<Shared>,
) -> Result<Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    let (width, state, heard) = (config.channels as usize, shared.clone(), heard.clone());
    let store = move |data: &[T], _: &cpal::InputCallbackInfo| {
        state.hearing.store(true, Ordering::Relaxed);
        if !state.go.load(Ordering::Acquire) {
            return;
        }
        let mut heard = heard.lock().unwrap();
        for frame in data.chunks_exact(width) {
            if heard[0].len() == frames {
                return;
            }
            heard.iter_mut().zip(&channels).for_each(|(h, c)| h.push(f32::from_sample(frame[*c as usize])));
        }
    };
    device.build_input_stream(config, store, fault(shared), None)
}

macro_rules! by_format {
    ($format:expr, $build:ident($($arg:expr),*)) => {
        match $format {
            SampleFormat::F32 => $build::<f32>($($arg),*),
            SampleFormat::I32 => $build::<i32>($($arg),*),
            _ => $build::<i16>($($arg),*),
        }
    };
}

/// Enregistre `frames` échantillons en jouant `signal`. Vide : écoute seulement.
/// Recommence si la carte perd un bloc en route.
pub fn record(wiring: &Wiring, sample_rate_hz: u32, signal: &[f32], frames: usize) -> Result<Take, String> {
    let mut lost = String::new();
    for _ in 0..TRIES {
        match once(wiring, sample_rate_hz, signal, frames)? {
            Ok(take) => return Ok(take),
            Err(fault) => lost = fault,
        }
    }
    Err(lost)
}

/// L'erreur intérieure vient du flux en marche : recommencer peut suffire.
fn once(wiring: &Wiring, sample_rate_hz: u32, signal: &[f32], frames: usize) -> Result<Result<Take, String>, String> {
    let shared = Arc::new(Shared::default());
    let channels: Vec<u16> = std::iter::once(wiring.mic_channel).chain(wiring.reference_channel).collect();
    let heard = Arc::new(Mutex::new(vec![Vec::with_capacity(frames); channels.len()]));

    let device = find(&wiring.input_id)?;
    let highest = channels.iter().copied().max().unwrap_or(0);
    let (setup, format) = config(device.supported_input_configs().map_err(text)?, highest, sample_rate_hz)?;
    let input = by_format!(format, listen(&device, setup, channels.clone(), frames, &heard, &shared)).map_err(text)?;
    let output = if signal.is_empty() {
        shared.playing.store(true, Ordering::Relaxed);
        None
    } else {
        let device = find(&wiring.output_id)?;
        let channel = wiring.output_channel;
        let (setup, format) = config(device.supported_output_configs().map_err(text)?, channel, sample_rate_hz)?;
        Some(by_format!(format, play(&device, setup, channel, signal.to_vec(), &shared)).map_err(text)?)
    };
    if let Some(output) = &output {
        output.play().map_err(text)?;
    }
    input.play().map_err(text)?;

    let wait = |done: &dyn Fn() -> bool, limit: Duration| {
        let start = Instant::now();
        while !done() && shared.fault.lock().unwrap().is_none() {
            if start.elapsed() > limit {
                return Err("la carte son ne répond pas".to_string());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    };
    wait(&|| shared.hearing.load(Ordering::Relaxed) && shared.playing.load(Ordering::Relaxed), PATIENCE)?;
    // Changer la fréquence d'une carte peut faire claquer ses premiers blocs.
    std::thread::sleep(Duration::from_millis(100));
    if let Some(e) = shared.fault.lock().unwrap().take() {
        return Ok(Err(e));
    }
    shared.go.store(true, Ordering::Release);
    let length = Duration::from_secs_f64(frames as f64 / f64::from(sample_rate_hz));
    wait(&|| heard.lock().unwrap()[0].len() == frames, length + PATIENCE)?;
    drop((input, output));
    // Un bloc perdu en route décalerait la fin du sweep.
    if let Some(e) = shared.fault.lock().unwrap().take() {
        return Ok(Err(e));
    }
    let mut heard = std::mem::take(&mut *heard.lock().unwrap()).into_iter();
    let mic = heard.next().expect("une voie au moins");
    if mic.iter().all(|v| *v == 0.0) {
        return Err("le micro ne donne rien du tout : vérifie la voie choisie, et que l'application a le droit \
                    d'utiliser le micro (Réglages Système, Confidentialité et sécurité, Micro)"
            .into());
    }
    let reference = heard.next();
    if !signal.is_empty() && reference.as_ref().is_some_and(|r| r.iter().all(|v| v.abs() < 1e-5)) {
        return Err("le retour de référence est muet : vérifie le câble, ou choisis « Aucun »".into());
    }
    Ok(Ok(Take { mic, reference }))
}
