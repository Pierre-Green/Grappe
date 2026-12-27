//! FIR à phase linéaire d'une boîte, à partir de ses gains par bande.
//!
//! Le nombre de points utiles est impair pour que le retard tombe sur un nombre entier
//! d'échantillons : c'est ce retard qu'il faut donner aux voies qui n'ont pas de FIR.
//! Toutes les boîtes ont la même longueur, même celles qui restent à plat :
//! c'est ce qui les garde en phase.

use realfft::RealFftPlanner;
use serde::Serialize;
use std::f64::consts::{PI, TAU};

/// Taille minimale de la FFT inverse. Dense devant la résolution du filtre : le repliement
/// temporel est négligeable.
const MIN_GRID: usize = 4096;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fir {
    pub sample_rate_hz: f64,
    pub taps: Vec<f64>,
}

/// Gain (dB) à une fréquence : interpolation linéaire en log-fréquence entre
/// bandes, palier au-delà des extrêmes.
pub fn interpolate_db(bands_hz: &[f64], gains_db: &[f64], f: f64) -> f64 {
    let Some(i) = bands_hz.iter().position(|b| *b >= f) else {
        return gains_db.last().copied().unwrap_or(0.0);
    };
    if i == 0 {
        return gains_db[0];
    }
    let t = (f / bands_hz[i - 1]).ln() / (bands_hz[i] / bands_hz[i - 1]).ln();
    gains_db[i - 1] + (gains_db[i] - gains_db[i - 1]) * t
}

impl Fir {
    /// `taps` : la place dont le processeur dispose. Un nombre pair en laisse un, à zéro.
    pub fn design(bands_hz: &[f64], gains_db: &[f64], sample_rate_hz: f64, taps: usize) -> Self {
        let half = (taps.saturating_sub(1) / 2).max(1);
        let grid = (4 * taps).max(MIN_GRID).next_power_of_two();
        let inverse = RealFftPlanner::<f64>::new().plan_fft_inverse(grid);
        // Réponse réelle et paire : phase nulle, recentrée ensuite sur le retard.
        let mut spectrum = inverse.make_input_vec();
        for (k, bin) in spectrum.iter_mut().enumerate() {
            let f = k as f64 / grid as f64 * sample_rate_hz;
            bin.re = 10f64.powf(interpolate_db(bands_hz, gains_db, f) / 20.0) / grid as f64;
        }
        let mut impulse = inverse.make_output_vec();
        inverse.process(&mut spectrum, &mut impulse).expect("tailles prévues par la FFT");
        let window = |n: usize| 0.5 + 0.5 * (PI * n as f64 / (half + 1) as f64).cos();
        let taps = (0..=2 * half).map(|i| i.abs_diff(half)).map(|n| impulse[n] * window(n)).collect();
        Self { sample_rate_hz, taps }
    }

    /// Retard, en échantillons entiers.
    pub fn delay_samples(&self) -> usize {
        self.taps.len() / 2
    }

    /// Gain linéaire réel à une fréquence, retard déduit. C'est lui, et non la
    /// courbe visée, que la prédiction applique.
    pub fn gain_at(&self, f: f64) -> f64 {
        let half = self.delay_samples();
        let w = TAU * f / self.sample_rate_hz;
        self.taps[half]
            + 2.0 * (1..=half).map(|n| self.taps[half + n] * (w * n as f64).cos()).sum::<f64>()
    }
}
