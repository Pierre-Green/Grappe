//! Une prise : un bout de réponse impulsionnelle autour du son direct, et le
//! spectre qu'on en tire une fois les réflexions coupées.
//!
//! La réponse est gardée brute. Changer la fenêtre, l'étalonnage ou la distance ne
//! redemande donc aucune mesure.

use super::sweep::forward;
use super::SPEED_OF_SOUND;
use grappe_loudspeaker::response::Complex;
use realfft::RealFftPlanner;
use serde::Serialize;
use std::f64::consts::{PI, TAU};

/// Durée gardée, dont `LEAD_S` avant l'arrivée attendue.
pub const KEPT_S: f64 = 0.15;
const LEAD_S: f64 = 0.01;
/// La fenêtre s'ouvre au moins ce temps avant l'arrivée du son, s.
const BEFORE_S: f64 = 0.001;
/// Et au plus celui-ci : il faut tenir dans `LEAD_S`, ouverture en fondu comprise.
const MOST_BEFORE_S: f64 = 0.004;
/// Écart admis entre la distance donnée et l'arrivée du son, s : 70 cm.
const SEARCH_S: f64 = 0.002;
/// Finesse visée de la transformée, Hz.
const RESOLUTION_HZ: f64 = 6.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Impulse {
    /// Temps du premier échantillon après le départ du signal, s.
    pub start_s: f64,
    /// Retard mesuré, et non déduit de la distance.
    pub timed: bool,
    /// À ajouter pour lire des dB SPL. `None` : micro pas étalonné.
    pub spl_offset_db: Option<f64>,
    /// Crête de l'enregistrement, dB sous le maximum de la carte.
    pub recorded_dbfs: f64,
    pub samples: Vec<f32>,
}

/// De quoi juger une prise.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quality {
    /// Distance déduite du temps de trajet, m. `None` sans retour de référence.
    pub heard_at_m: Option<f64>,
    /// Son direct au-dessus du fond qui reste en fin de réponse, dB.
    pub dynamic_db: f64,
    pub recorded_dbfs: f64,
}

pub fn kept(sample_rate_hz: f64) -> usize {
    (KEPT_S * sample_rate_hz).round() as usize
}

fn loudest(samples: &[f32], range: std::ops::Range<usize>) -> usize {
    let start = range.start;
    let part = &samples[range];
    start + (0..part.len()).max_by(|a, b| part[*a].abs().total_cmp(&part[*b].abs())).unwrap_or(0)
}

impl Impulse {
    /// Découpe la réponse complète. `searched` : là où peut être le son direct,
    /// quand le retard de la carte son est inconnu.
    pub fn cut(response: &[f64], searched: usize, sample_rate_hz: f64, distance_m: f64, timed: bool) -> Self {
        let expected = distance_m / SPEED_OF_SOUND;
        let lead = (LEAD_S * sample_rate_hz).round() as i64;
        let (first, start_s) = if timed {
            let first = (expected * sample_rate_hz).round() as i64 - lead;
            (first, first as f64 / sample_rate_hz)
        } else {
            // Le plus fort est pris pour le son direct, et posé à la distance donnée.
            let peak = (0..searched.min(response.len()))
                .max_by(|a, b| response[*a].abs().total_cmp(&response[*b].abs()))
                .unwrap_or(0) as i64;
            (peak - lead, expected - lead as f64 / sample_rate_hz)
        };
        let n = response.len() as i64;
        let samples = (0..kept(sample_rate_hz) as i64).map(|i| response[(first + i).rem_euclid(n) as usize] as f32);
        Self { start_s, timed, spl_offset_db: None, recorded_dbfs: f64::NEG_INFINITY, samples: samples.collect() }
    }

    /// Échantillon où arrive le son direct.
    fn arrival(&self, sample_rate_hz: f64, distance_m: f64) -> usize {
        let last = self.samples.len() - 1;
        let at = |s: f64| ((s * sample_rate_hz).round().max(0.0) as usize).min(last);
        let expected = distance_m / SPEED_OF_SOUND - self.start_s;
        loudest(&self.samples, at(expected - SEARCH_S)..at(expected + SEARCH_S) + 1)
    }

    pub fn quality(&self, sample_rate_hz: f64) -> Quality {
        let peak = loudest(&self.samples, 0..self.samples.len());
        let tail = &self.samples[self.samples.len() * 4 / 5..];
        let noise = tail.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / tail.len() as f64;
        Quality {
            heard_at_m: self.timed.then(|| (self.start_s + peak as f64 / sample_rate_hz) * SPEED_OF_SOUND),
            dynamic_db: 10.0 * (f64::from(self.samples[peak]).powi(2) / noise.max(1e-30)).max(1e-30).log10(),
            recorded_dbfs: self.recorded_dbfs,
        }
    }
}

/// Coupe ce qui suit le son direct, et dit jusqu'où descend ce qu'il reste.
#[derive(Clone, Debug)]
pub struct Window {
    sample_rate_hz: f64,
    /// Temps gardé après l'arrivée du son, s.
    after_s: f64,
    size: usize,
    bins: std::ops::Range<usize>,
}

impl Window {
    /// `band_hz` : ce qu'a joué le sweep.
    pub fn new(sample_rate_hz: f64, after_s: f64, band_hz: [f64; 2]) -> Result<Self, String> {
        if !(0.001..=KEPT_S - LEAD_S).contains(&after_s) {
            return Err(format!("fenêtre : de 1 à {:.0} ms", (KEPT_S - LEAD_S) * 1000.0));
        }
        let size = ((sample_rate_hz / RESOLUTION_HZ) as usize).max(kept(sample_rate_hz)).next_power_of_two();
        let step = sample_rate_hz / size as f64;
        // Une période doit tenir dans la fenêtre : dessous, la courbe ne dit rien.
        let low = band_hz[0].max(1.0 / after_s);
        let bins = (low / step).ceil().max(1.0) as usize..((band_hz[1] / step).floor() as usize + 1).min(size / 2);
        if bins.len() < 2 {
            return Err("fenêtre trop courte pour cette bande".into());
        }
        Ok(Self { sample_rate_hz, after_s, size, bins })
    }

    pub fn frequencies_hz(&self) -> Vec<f32> {
        self.bins.clone().map(|k| (k as f64 * self.sample_rate_hz / self.size as f64) as f32).collect()
    }

    /// Poids d'un échantillon, à `t` secondes de l'arrivée.
    fn weight(&self, t: f64) -> f64 {
        // Une fenêtre longue sert au grave. Deux haut-parleurs écartés n'y arrivent pas ensemble,
        // et le plus fort, sur lequel elle se cale, peut être le second.
        let before = (self.after_s / 10.0).clamp(BEFORE_S, MOST_BEFORE_S);
        let fade = 0.25 * self.after_s;
        let rise = |x: f64| 0.5 - 0.5 * (PI * x.clamp(0.0, 1.0)).cos();
        rise((t + 2.0 * before) / before) * rise((self.after_s - t) / fade)
    }

    /// Le spectre d'une prise ; 0 dB vaut 1, trajet compris dans la phase.
    pub fn spectrum(&self, planner: &mut RealFftPlanner<f64>, impulse: &Impulse, distance_m: f64) -> Vec<Complex> {
        let arrival = impulse.arrival(self.sample_rate_hz, distance_m) as f64;
        let weighted: Vec<f32> = impulse
            .samples
            .iter()
            .enumerate()
            .map(|(i, v)| (f64::from(*v) * self.weight((i as f64 - arrival) / self.sample_rate_hz)) as f32)
            .collect();
        let gain = 10f64.powf(impulse.spl_offset_db.unwrap_or(0.0) / 20.0);
        let step = self.sample_rate_hz / self.size as f64;
        let all = forward(planner, &weighted, self.size);
        self.bins
            .clone()
            .map(|k| {
                let (s, c) = (-TAU * k as f64 * step * impulse.start_s).sin_cos();
                let z = all[k] * gain;
                [(z.re * c - z.im * s) as f32, (z.re * s + z.im * c) as f32]
            })
            .collect()
    }
}
