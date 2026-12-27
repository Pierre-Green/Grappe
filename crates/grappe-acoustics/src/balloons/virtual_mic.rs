//! Un micro virtuel : le ballon qu'aurait relevé un vrai banc autour d'une source dont
//! on connaît la solution exacte.

use super::balloon::Grid;
use super::{Air, Complex};
use glam::DVec3;
use std::f64::consts::{PI, TAU};

/// 2·J1(x)/x, la directivité d'un piston circulaire dans un écran infini.
pub fn piston(x: f64) -> f64 {
    if x.abs() < 1e-6 {
        return 1.0;
    }
    // Intégrale de Bessel : périodique, la somme converge plus vite que toute puissance.
    let n = 64 + x.abs() as usize;
    let j1 = (0..n).map(|i| (i as f64 + 0.5) * PI / n as f64).map(|t| (t - x * t.sin()).cos()).sum::<f64>() / n as f64;
    2.0 * j1 / x
}

/// Une source idéale, axe vers +X. Rayon nul : monopôle. 1 Pa/V à 1 m dans l'axe.
#[derive(Clone, Copy, Debug)]
pub struct Ideal {
    pub position: DVec3,
    pub radius_m: f64,
}

impl Ideal {
    /// Pression exacte en champ lointain du piston, Pa/V.
    pub fn pressure(&self, point: DVec3, f: f64, air: &Air) -> Complex {
        let path = point - self.position;
        let range = path.length();
        let k = TAU * f / air.speed();
        let off_axis = path.y.hypot(path.z) / range;
        let level = piston(k * self.radius_m * off_axis) / range * 10f64.powf(-air.absorption_db_per_m(f) * range / 20.0);
        Complex::from_polar(level, 0.0) * Complex::from_polar(1.0, -k * range)
    }

    /// Relevé autour de l'origine, délai `distance / c` retiré, valeurs du format Grain.
    pub fn record(&self, grid: &Grid, distance_m: f64, frequencies: &[f64], air: &Air) -> Vec<[f32; 2]> {
        let delay = distance_m / air.speed();
        grid.directions().flat_map(|d| {
            frequencies.iter().map(move |f| {
                let v = self.pressure(d * distance_m, *f, air) * distance_m * Complex::from_polar(1.0, TAU * f * delay);
                [v.re as f32, v.im as f32]
            })
        }).collect()
    }
}
