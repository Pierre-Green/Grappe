//! Sweep logarithmique et déconvolution.
//!
//! La fréquence monte d'autant d'octaves par seconde du début à la fin. Une fois
//! la réponse retrouvée, la distorsion tombe **avant** le son direct : la fenêtre
//! l'écarte, ce qu'un bruit rose ne permet pas.

use realfft::num_complex::Complex64;
use realfft::RealFftPlanner;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// Fondus d'entrée et de sortie : une coupure nette claque dans l'aigu.
const FADE_IN_S: f64 = 0.02;
const FADE_OUT_S: f64 = 0.005;
/// Sous ce niveau par rapport au plus fort du sweep, on ne divise plus : il n'y a
/// que du bruit.
const FLOOR_DB: f64 = -60.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sweep {
    pub from_hz: f64,
    pub to_hz: f64,
    pub duration_s: f64,
    /// Crête du signal, dB sous le maximum de la carte son.
    pub level_dbfs: f64,
}

impl Sweep {
    pub fn check(&self, sample_rate_hz: f64) -> Result<(), String> {
        let ok = self.from_hz >= 5.0
            && self.from_hz * 2.0 <= self.to_hz
            && self.to_hz <= 0.48 * sample_rate_hz
            && (0.1..=30.0).contains(&self.duration_s)
            && (-90.0..=0.0).contains(&self.level_dbfs);
        ok.then_some(()).ok_or_else(|| {
            format!("sweep impossible : de {} à {} Hz à {} Hz d'échantillonnage", self.from_hz, self.to_hz, sample_rate_hz)
        })
    }

    pub fn amplitude(&self) -> f64 {
        10f64.powf(self.level_dbfs / 20.0)
    }

    pub fn samples(&self, sample_rate_hz: f64) -> Vec<f32> {
        let n = (self.duration_s * sample_rate_hz) as usize;
        let rate = (self.to_hz / self.from_hz).ln() / self.duration_s;
        let fade = |t: f64, length: f64| 0.5 - 0.5 * (std::f64::consts::PI * (t / length).clamp(0.0, 1.0)).cos();
        (0..n)
            .map(|i| {
                let t = i as f64 / sample_rate_hz;
                let phase = TAU * self.from_hz / rate * ((rate * t).exp() - 1.0);
                let edges = fade(t, FADE_IN_S) * fade(self.duration_s - t, FADE_OUT_S);
                (self.amplitude() * edges * phase.sin()) as f32
            })
            .collect()
    }
}

/// Remonte des enregistrements à la réponse impulsionnelle. Préparé une fois pour
/// toute une série : les transformées sont longues.
pub struct Deconvolver {
    size: usize,
    /// Conjugué du sweep sur son énergie, plancher compris.
    inverse: Vec<Complex64>,
    planner: RealFftPlanner<f64>,
}

impl Deconvolver {
    /// `recorded` : longueur d'un enregistrement, échantillons.
    pub fn new(sweep: &[f32], recorded: usize) -> Self {
        // De la place derrière, sinon la fin de la réponse reviendrait au début.
        let size = (recorded + sweep.len()).next_power_of_two();
        let mut planner = RealFftPlanner::new();
        let spectrum = forward(&mut planner, sweep, size);
        let strongest = spectrum.iter().map(Complex64::norm_sqr).fold(0.0, f64::max);
        let floor = strongest * 10f64.powf(FLOOR_DB / 10.0);
        let inverse = spectrum.iter().map(|x| x.conj() / (x.norm_sqr() + floor)).collect();
        Self { size, inverse, planner }
    }

    /// Réponse du micro au signal joué, le temps 0 au départ du sweep.
    ///
    /// `reference` : ce qui est vraiment sorti de la carte, enregistré en même
    /// temps. Il ne donne que la phase, donc le retard de la carte et sa dérive ;
    /// le niveau reste celui du micro face au signal envoyé.
    ///
    /// Les temps négatifs sont à la fin du tableau.
    pub fn response(&mut self, mic: &[f32], reference: Option<&[f32]>) -> Vec<f64> {
        let mut spectrum = forward(&mut self.planner, mic, self.size);
        spectrum.iter_mut().zip(&self.inverse).for_each(|(y, i)| *y *= i);
        if let Some(reference) = reference {
            let played = forward(&mut self.planner, reference, self.size);
            for ((h, r), i) in spectrum.iter_mut().zip(&played).zip(&self.inverse) {
                let turn = r * i;
                let size = turn.norm();
                if size > 0.0 {
                    *h *= turn.conj() / size;
                }
            }
        }
        // Continu et Nyquist sont réels.
        spectrum[0].im = 0.0;
        spectrum[self.size / 2].im = 0.0;
        let mut out = vec![0.0; self.size];
        self.planner.plan_fft_inverse(self.size).process(&mut spectrum, &mut out).expect("tailles accordées");
        out.iter_mut().for_each(|v| *v /= self.size as f64);
        out
    }
}

pub(super) fn forward(planner: &mut RealFftPlanner<f64>, signal: &[f32], size: usize) -> Vec<Complex64> {
    let mut padded: Vec<f64> = signal.iter().map(|v| f64::from(*v)).collect();
    padded.resize(size, 0.0);
    let plan = planner.plan_fft_forward(size);
    let mut out = plan.make_output_vec();
    plan.process(&mut padded, &mut out).expect("tailles accordées");
    out
}
