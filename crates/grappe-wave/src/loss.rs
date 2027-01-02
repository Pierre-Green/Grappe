//! L'admittance d'une paroi, rendue dans le temps.
//!
//! Elle dépend de la fréquence : on l'approche par une constante et trois filtres passe-haut du
//! premier ordre, `s / (s + b)`, tous à coefficients positifs. Une telle somme ne peut que
//! retirer de l'énergie. Les sols poreux, dont l'admittance suit à peu près `√s`, s'y prêtent
//! bien.

use crate::dispersion::Dispersion;
use num_complex::Complex64;
use std::f64::consts::TAU;

pub const POLES: usize = 3;
const POLES_HZ: [f64; POLES] = [12.0, 80.0, 500.0];

/// Un filtre, pas à pas : `u = gain·v + m`, puis `m ← gain·(keep·u − v)`.
#[derive(Clone, Copy, Debug)]
pub struct Pole {
    pub gain: f32,
    pub keep: f32,
}

pub fn poles(d: &Dispersion) -> [Pole; POLES] {
    POLES_HZ.map(|hz| {
        let c = TAU * hz * d.dt_s / 2.0;
        Pole { gain: (1.0 / (1.0 + c)) as f32, keep: (1.0 - c) as f32 }
    })
}

/// La constante, puis le poids de chaque filtre.
pub fn fit(d: &Dispersion, low_hz: f64, high_hz: f64, admittance: &dyn Fn(f64) -> Complex64) -> [f32; POLES + 1] {
    const LINES: usize = 24;
    let poles = poles(d);
    let (mut normal, mut right) = ([[0.0; POLES + 1]; POLES + 1], [0.0; POLES + 1]);
    for i in 0..LINES {
        let hz = low_hz * (high_hz / low_hz).powf(i as f64 / (LINES - 1) as f64);
        let z = Complex64::from_polar(1.0, -d.angle(hz));
        let terms: [Complex64; POLES + 1] = std::array::from_fn(|i| match i.checked_sub(1) {
            None => 1.0.into(),
            Some(p) => f64::from(poles[p].gain) * (1.0 - z) / (1.0 - f64::from(poles[p].gain * poles[p].keep) * z),
        });
        let wanted = admittance(hz) * d.admittance(hz);
        let weight = 1.0 / wanted.norm_sqr().max(1e-12);
        for (a, x) in terms.iter().enumerate() {
            right[a] += weight * (x.conj() * wanted).re;
            for (b, y) in terms.iter().enumerate() {
                normal[a][b] += weight * (x.conj() * y).re;
            }
        }
    }
    // Moindres carrés à inconnues positives, une inconnue à la fois.
    let mut out = [0.0f64; POLES + 1];
    for _ in 0..20_000 {
        for a in 0..=POLES {
            let others: f64 = (0..=POLES).filter(|b| *b != a).map(|b| normal[a][b] * out[b]).sum();
            out[a] = ((right[a] - others) / normal[a][a]).max(0.0);
        }
    }
    out.map(|v| v as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une admittance en racine de la fréquence, comme celle d'un sol poreux.
    #[test]
    fn a_soft_ground_is_followed_over_the_whole_low_end() {
        let d = Dispersion::new(0.28, 343.0);
        let soft = |hz: f64| 0.03 * Complex64::new(0.0, hz / 100.0).sqrt();
        let found = fit(&d, 25.0, 176.0, &soft);
        for hz in [30.0, 60.0, 100.0, 170.0] {
            let z = Complex64::from_polar(1.0, -d.angle(hz));
            let filters: Complex64 = poles(&d).iter().zip(&found[1..]).map(|(p, w)| f64::from(w * p.gain) * (1.0 - z) / (1.0 - f64::from(p.gain * p.keep) * z)).sum();
            let wanted = soft(hz) * d.admittance(hz);
            let error = (filters + f64::from(found[0]) - wanted).norm() / wanted.norm();
            assert!(error < 0.06, "{hz} Hz : {error}");
        }
    }
}
