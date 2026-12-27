//! Lire un morceau en boucle à la fréquence de la carte son.

use std::f64::consts::PI;
use std::sync::Arc;

/// Un morceau décodé, une liste d'échantillons par voie, toutes de même longueur.
pub struct Track {
    pub sample_rate_hz: u32,
    pub tracks: Vec<Vec<f32>>,
}

/// Passages par zéro du sinus cardinal, de chaque côté.
const ZEROS: f64 = 32.0;
/// Coupure, en part de la plus basse des deux demi-fréquences.
const CUTOFF: f64 = 0.94;
/// Fenêtre de Kaiser : environ −90 dB hors bande.
const BETA: f64 = 9.0;

#[derive(Clone)]
pub struct Reader {
    track: Arc<Track>,
    /// Le pas vaut `step / phases` échantillons du morceau.
    step: usize,
    phases: usize,
    /// Un filtre par phase, à la suite ; vide si les fréquences sont égales.
    filters: Arc<[f32]>,
    taps: usize,
    at: usize,
    phase: usize,
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn bessel(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..60 {
        term *= (x / 2.0 / f64::from(k)).powi(2);
        sum += term;
    }
    sum
}

impl Reader {
    /// `None` : le morceau est vide.
    pub fn new(track: Arc<Track>, sample_rate_hz: u32) -> Option<Self> {
        if track.sample_rate_hz == 0 || track.tracks.first().is_none_or(Vec::is_empty) {
            return None;
        }
        let (from, to) = (track.sample_rate_hz as usize, sample_rate_hz as usize);
        let shared = gcd(from, to);
        let (step, phases) = (from / shared, to / shared);
        let mut reader = Self { track, step, phases, filters: Arc::new([]), taps: 1, at: 0, phase: 0 };
        if step == phases {
            return Some(reader);
        }
        let band = CUTOFF * (to as f64 / from as f64).min(1.0);
        let half = (ZEROS / band).ceil();
        reader.taps = 2 * half as usize;
        let mut filters = Vec::with_capacity(phases * reader.taps);
        for phase in 0..phases {
            let filter: Vec<f64> = (0..reader.taps)
                .map(|k| {
                    let t = k as f64 - (half - 1.0) - phase as f64 / phases as f64;
                    let x = PI * t * band;
                    let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
                    sinc * bessel(BETA * (1.0 - (t / half).powi(2)).max(0.0).sqrt())
                })
                .collect();
            let sum: f64 = filter.iter().sum();
            filters.extend(filter.iter().map(|v| (v / sum) as f32));
        }
        reader.filters = filters.into();
        Some(reader)
    }

    /// Où en est la lecture, s.
    pub fn position_s(&self) -> f64 {
        self.at as f64 / f64::from(self.track.sample_rate_hz)
    }

    /// Le même morceau, repris à cet instant. Au-delà de la fin : tout au bout.
    pub fn moved_to(&self, seconds: f64) -> Self {
        let at = (seconds.max(0.0) * f64::from(self.track.sample_rate_hz)) as usize;
        Self { at: at.min(self.track.tracks[0].len() - 1), phase: 0, ..self.clone() }
    }

    /// Ajoute la suite du morceau, au gain donné pour chaque échantillon. Une seule voie
    /// va dans tous les canaux.
    pub fn add_to(&mut self, channels: &mut [Vec<f32>], gains: &[f32]) {
        let frames = self.track.tracks[0].len();
        for (i, gain) in gains.iter().enumerate() {
            for (c, out) in channels.iter_mut().enumerate() {
                let voice = if self.track.tracks.len() == 1 { 0 } else { c };
                let Some(samples) = self.track.tracks.get(voice) else { continue };
                out[i] += gain * self.sample(samples);
            }
            self.phase += self.step;
            self.at = (self.at + self.phase / self.phases) % frames;
            self.phase %= self.phases;
        }
    }

    fn sample(&self, samples: &[f32]) -> f32 {
        if self.filters.is_empty() {
            return samples[self.at];
        }
        let filter = &self.filters[self.phase * self.taps..][..self.taps];
        let before = self.taps / 2 - 1;
        if self.at >= before && self.at - before + self.taps <= samples.len() {
            return samples[self.at - before..].iter().zip(filter).map(|(s, h)| s * h).sum();
        }
        // Aux deux bouts, le morceau se continue lui-même.
        let n = samples.len();
        let first = (self.at + n - before % n) % n;
        filter.iter().enumerate().map(|(k, h)| samples[(first + k) % n] * h).sum()
    }
}
