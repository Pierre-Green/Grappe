//! La pression que des sources posées dans la salle produisent en des points.

use super::filter::Filter;
use super::{Atmosphere, Complex, Loudspeaker, Source};
use glam::{DQuat, DVec3};
use num_complex::Complex32;
use std::f64::consts::TAU;

/// L'air de la salle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    pub atmosphere: Atmosphere,
    /// Faux : sans absorption, pour comparer à une solution exacte.
    pub absorption: bool,
}

impl Air {
    pub fn speed(&self) -> f64 {
        self.atmosphere.speed_of_sound()
    }
    pub fn absorption_db_per_m(&self, f: f64) -> f64 {
        if self.absorption { self.atmosphere.absorption_db_per_m(f) } else { 0.0 }
    }
}

/// Ce que l'ampli envoie sur une entrée.
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// Tension efficace avant gain et filtres, V.
    pub voltage_v: f64,
    pub gain_db: f64,
    pub delay_s: f64,
    pub inverted: bool,
    pub filters: Vec<Filter>,
}

impl Drive {
    pub fn volts(voltage_v: f64) -> Self {
        Self { voltage_v, gain_db: 0.0, delay_s: 0.0, inverted: false, filters: Vec::new() }
    }
    /// Tension complexe envoyée, V. `None` : un filtre est inconnu à cette fréquence.
    pub fn voltage(&self, f: f64) -> Option<Complex> {
        let sign = if self.inverted { -1.0 } else { 1.0 };
        let base = Complex::from_polar(self.voltage_v * 10f64.powf(self.gain_db / 20.0), -TAU * f * self.delay_s) * sign;
        self.filters.iter().try_fold(base, |v, filter| Some(v * filter.response(f)?))
    }
}

/// Une source dans la salle.
pub struct PlacedSource<'a> {
    source: &'a Source,
    position: DVec3,
    /// Repère de la source → repère de la salle.
    orientation: DQuat,
    /// Tension aux bornes, V, par fréquence. `None` : inconnue. Zéro : la source se tait.
    voltage: Vec<Option<Complex>>,
}

/// Toutes les sources d'une scène, aux fréquences du calcul.
pub struct Field<'a> {
    pub sources: Vec<PlacedSource<'a>>,
    frequencies: &'a [f64],
    speed: f64,
    /// Népers par mètre, par fréquence.
    absorption: Vec<f64>,
}

/// Ce qu'on sait en un point.
#[derive(Clone, Debug, PartialEq)]
pub struct PointResult {
    /// Pa efficaces, par fréquence. `None` : une donnée nécessaire est inconnue.
    pub pressure: Vec<Option<Complex>>,
    /// Fréquence au-delà de laquelle le point est trop près d'une source pour que son
    /// ballon vaille encore. `None` : dimensions d'une source inconnues.
    pub far_field_up_to_hz: Option<f64>,
}

impl<'a> Field<'a> {
    pub fn new(frequencies: &'a [f64], air: Air) -> Self {
        let neper = |f: &f64| air.absorption_db_per_m(*f) * std::f64::consts::LN_10 / 20.0;
        Self { sources: Vec::new(), frequencies, speed: air.speed(), absorption: frequencies.iter().map(neper).collect() }
    }

    /// Pose une enceinte. `drive` donne le réglage de chaque entrée.
    pub fn place(
        &mut self,
        speaker: &'a Loudspeaker,
        position: DVec3,
        orientation: DQuat,
        mut drive: impl FnMut(&str) -> Result<Drive, String>,
    ) -> Result<(), String> {
        for source in &speaker.sources {
            let drive = drive(&source.input)?;
            let voltage = self.frequencies.iter().enumerate().map(|(i, f)| {
                if drive.voltage_v == 0.0 || !source.plays(*f) {
                    return Some(Complex::ZERO);
                }
                if !source.balloon.covered[i] {
                    return None;
                }
                Some(drive.voltage(*f)? * source.passive[i]? * source.polarity)
            });
            self.sources.push(PlacedSource {
                source,
                position: position + orientation * source.position,
                orientation: orientation * source.orientation,
                voltage: voltage.collect(),
            });
        }
        Ok(())
    }

    fn at(&self, point: DVec3, response: &mut [Complex32]) -> PointResult {
        let mut sum = vec![Complex::ZERO; self.frequencies.len()];
        let mut known = vec![true; self.frequencies.len()];
        let mut limit = Some(f64::INFINITY);
        for s in &self.sources {
            if s.voltage.iter().all(|v| *v == Some(Complex::ZERO)) {
                continue;
            }
            let path = point - s.position;
            let range = path.length();
            limit = limit.zip(s.source.far_field_hz(range, self.speed)).map(|(a, b)| a.min(b));
            let stencil = s.source.balloon.stencil(s.orientation.inverse() * (path / range));
            // Sur la source même, ou dans une direction jamais mesurée.
            let blind = range < 1e-6 || stencil.is_empty();
            if !blind {
                s.source.balloon.read(&stencil, response);
            }
            for (i, voltage) in s.voltage.iter().enumerate() {
                match voltage {
                    Some(v) if *v == Complex::ZERO => {}
                    Some(v) if !blind => {
                        let phase = -TAU * self.frequencies[i] / self.speed * range;
                        let spread = Complex::from_polar((-self.absorption[i] * range).exp() / range, phase);
                        sum[i] += v * Complex::new(response[i].re as f64, response[i].im as f64) * spread;
                    }
                    _ => known[i] = false,
                }
            }
        }
        PointResult { pressure: sum.into_iter().zip(known).map(|(p, ok)| ok.then_some(p)).collect(), far_field_up_to_hz: limit }
    }

    /// Pression en chaque point, dans l'ordre. Réparti sur les cœurs ; le résultat ne
    /// dépend pas de leur nombre.
    pub fn pressures(&self, points: &[DVec3]) -> Vec<PointResult> {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        let share = points.len().div_ceil(cores).max(1);
        std::thread::scope(|scope| {
            let workers: Vec<_> = points.chunks(share).map(|part| {
                scope.spawn(move || {
                    let mut response = vec![Complex32::ZERO; self.frequencies.len()];
                    part.iter().map(|p| self.at(*p, &mut response)).collect::<Vec<_>>()
                })
            }).collect();
            workers.into_iter().flat_map(|w| w.join().expect("calcul interrompu")).collect()
        })
    }
}
