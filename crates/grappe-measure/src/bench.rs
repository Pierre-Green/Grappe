//! Le banc qui oriente l'enceinte.
//!
//! Un pilote n'a qu'à savoir aller à un angle et s'arrêter. Le seul pour l'instant
//! est simulé, avec sa propre enceinte : tout l'assistant se répète sans matériel.

use super::SPEED_OF_SOUND;
use grappe_loudspeaker::{Mic, MicAngles};

pub trait Positioner {
    /// Place le micro à ces angles vu de l'enceinte. Ne rend la main qu'une fois
    /// tout immobile : ce qui bouge encore s'entend.
    fn move_to(&mut self, angles: &MicAngles) -> Result<(), String>;
}

/// Vitesse supposée des deux axes, degrés par seconde.
pub const SPEED_DEG_S: f64 = 20.0;
/// Freins et amortissement, s.
pub const SETTLE_S: f64 = 0.6;

#[derive(Default)]
pub struct SimulatedBench;

impl Positioner for SimulatedBench {
    fn move_to(&mut self, _: &MicAngles) -> Result<(), String> {
        Ok(())
    }
}

/// Durée des déplacements d'un tel banc, s. Les deux axes partent ensemble.
pub fn travel_s(mics: &[Mic]) -> f64 {
    let angles: Vec<MicAngles> = mics.iter().map(Mic::angles).collect();
    let step = |w: &[MicAngles]| {
        let turn = (w[1].horizontal_deg - w[0].horizontal_deg).abs();
        let turn = turn.min(360.0 - turn);
        turn.max((w[1].vertical_deg - w[0].vertical_deg).abs()) / SPEED_DEG_S
    };
    angles.windows(2).map(step).sum::<f64>() + SETTLE_S * mics.len() as f64
}

/// Retard d'une carte son imaginaire, s.
const LATENCY_S: f64 = 0.031;
/// Le sol, vu comme un second trajet plus long, s.
const FLOOR_S: f64 = 0.012;

/// Ce qu'enregistrerait un micro à cette place : micro, puis retour de référence.
/// L'enceinte perd ses aigus hors de l'axe, plus vite en vertical.
pub fn simulated_take(played: &[f32], recorded: usize, sample_rate_hz: f64, mic: &Mic) -> [Vec<f32>; 2] {
    let d = mic.direction();
    let off = (1.0 - d.x) * (1.0 + d.z * d.z);
    let corner_hz = 20_000.0 / (1.0 + 12.0 * off);
    let keep = (-std::f64::consts::TAU * corner_hz / sample_rate_hz).exp();
    let gain = 0.5 * 10f64.powf(-0.4 * off) / mic.distance_m;
    let mut low = 0.0;
    let radiated: Vec<f64> = played
        .iter()
        .map(|v| {
            low = f64::from(*v) * (1.0 - keep) + low * keep;
            low * gain
        })
        .collect();
    let mut out = [vec![0f32; recorded], vec![0f32; recorded]];
    let latency = (LATENCY_S * sample_rate_hz) as usize;
    let travel = mic.distance_m / SPEED_OF_SOUND;
    for (after_s, level) in [(travel, 1.0), (travel + FLOOR_S, 0.35)] {
        let first = latency + (after_s * sample_rate_hz).round() as usize;
        out[0].iter_mut().skip(first).zip(&radiated).for_each(|(o, v)| *o += (level * v) as f32);
    }
    out[1].iter_mut().skip(latency).zip(played).for_each(|(o, v)| *o += 0.8 * v);
    // Un fond de souffle, toujours le même : la simulation doit être répétable.
    let mut seed = 0x9E37_79B9_u32;
    for v in &mut out[0] {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        *v += (f64::from(seed) / f64::from(u32::MAX) - 0.5) as f32 * 2e-5;
    }
    out
}
