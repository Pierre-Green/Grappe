//! Égaliseur paramétrique : une courbe suivie par le moins de filtres possible.
//!
//! Les filtres sont ceux du « cookbook » de R. Bristow-Johnson, du second ordre.
//! Le Q d'une cloche y règle sa largeur **à la moitié du gain en dB**, la même en
//! bosse et en creux. D'autres processeurs définissent leur Q autrement : la
//! largeur en octaves, et surtout les coefficients, lèvent l'ambiguïté.

use super::source::Complex;
use serde::{Deserialize, Serialize};
use std::f64::consts::{LN_2, TAU};

/// Écart admis entre les filtres et la courbe, dB : le modèle n'est pas plus
/// précis, un filtre de plus ne corrigerait rien.
const TOLERANCE_DB: f64 = 1.0;
const MAX_FILTERS: usize = 3;
const GAIN_STEP_DB: f64 = 0.5;
const MAX_GAIN_STEPS: i32 = 24;
const BELL_Q: [f64; 6] = [0.5, 0.7, 1.0, 1.4, 2.0, 3.0];
/// Second ordre sans bosse (Butterworth).
const SHELF_Q: f64 = 0.71;
const FREQUENCIES_HZ: [f64; 20] = [
    80.0, 90.0, 100.0, 112.0, 125.0, 140.0, 160.0, 180.0, 200.0, 224.0, 250.0, 280.0, 315.0, 355.0,
    400.0, 500.0, 630.0, 800.0, 1000.0, 1250.0,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PeqKind {
    /// `frequency_hz` est le centre.
    Bell,
    /// Plateau de `gain_db` dans le grave ; `frequency_hz` est à mi-gain.
    LowShelf,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Peq {
    pub kind: PeqKind,
    pub frequency_hz: f64,
    pub gain_db: f64,
    pub q: f64,
}

impl Peq {
    /// Largeur à mi-gain d'une cloche, octaves.
    pub fn octaves(&self) -> f64 {
        2.0 / LN_2 * (1.0 / (2.0 * self.q)).asinh()
    }

    /// Réponse, module et phase, du filtre analogique ; à ces fréquences, le filtre
    /// numérique s'y confond.
    pub fn response(&self, f: f64) -> Complex {
        let a = 10f64.powf(self.gain_db / 40.0);
        let w = f / self.frequency_hz;
        let at = |re: f64, im: f64| Complex { re, im };
        match self.kind {
            PeqKind::Bell => {
                let re = 1.0 - w * w;
                at(re, w * a / self.q).over(at(re, w / (a * self.q)))
            }
            PeqKind::LowShelf => {
                let im = w * a.sqrt() / self.q;
                at(a - w * w, im).over(at(1.0 - a * w * w, im)).scaled(a)
            }
        }
    }

    /// Son module, dB.
    pub fn response_db(&self, f: f64) -> f64 {
        10.0 * self.response(f).norm_sqr().log10()
    }

    /// `[b0, b1, b2, a1, a2]`, avec a0 = 1 et
    /// y = b0·x + b1·x1 + b2·x2 − a1·y1 − a2·y2.
    pub fn biquad(&self, sample_rate_hz: f64) -> [f64; 5] {
        let a = 10f64.powf(self.gain_db / 40.0);
        let (sin, cos) = (TAU * self.frequency_hz / sample_rate_hz).sin_cos();
        let alpha = sin / (2.0 * self.q);
        let (b, d) = match self.kind {
            PeqKind::Bell => (
                [1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a],
                [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a],
            ),
            PeqKind::LowShelf => {
                let (up, down, slope) = (a + 1.0, a - 1.0, 2.0 * a.sqrt() * alpha);
                (
                    [
                        a * (up - down * cos + slope),
                        2.0 * a * (down - up * cos),
                        a * (up - down * cos - slope),
                    ],
                    [up + down * cos + slope, -2.0 * (down + up * cos), up + down * cos - slope],
                )
            }
        };
        [b[0] / d[0], b[1] / d[0], b[2] / d[0], d[1] / d[0], d[2] / d[0]]
    }
}

pub fn response_db(filters: &[Peq], f: f64) -> f64 {
    filters.iter().map(|p| p.response_db(f)).sum()
}

/// Le moins de filtres qui suivent `curve` (Hz, dB) à `TOLERANCE_DB` près ; à
/// défaut, les `MAX_FILTERS` meilleurs. Aucun si la courbe est déjà plate.
pub fn fit(curve: &[(f64, f64)]) -> Vec<Peq> {
    let worst = |filters: &[Peq]| {
        curve.iter().map(|(f, db)| (db - response_db(filters, *f)).abs()).fold(0.0, f64::max)
    };
    let mut filters: Vec<Peq> = Vec::new();
    while worst(&filters) > TOLERANCE_DB && filters.len() < MAX_FILTERS {
        filters.push(best(curve, &filters));
        // Chaque filtre est repris en tenant compte des autres.
        for _ in 0..4 {
            for i in 0..filters.len() {
                filters.remove(i);
                filters.insert(i, best(curve, &filters));
            }
        }
    }
    filters.retain(|p| p.gain_db != 0.0);
    filters.sort_by(|a, b| a.frequency_hz.total_cmp(&b.frequency_hz));
    filters
}

/// Le filtre qui, ajouté aux `others`, suit le mieux la courbe.
fn best(curve: &[(f64, f64)], others: &[Peq]) -> Peq {
    let left: Vec<(f64, f64)> = curve.iter().map(|(f, db)| (*f, db - response_db(others, *f))).collect();
    let shapes = BELL_Q.map(|q| (PeqKind::Bell, q)).into_iter().chain([(PeqKind::LowShelf, SHELF_Q)]);
    let mut found = (f64::INFINITY, Peq { kind: PeqKind::Bell, frequency_hz: 100.0, gain_db: 0.0, q: 1.0 });
    let limit = curve.last().map_or(0.0, |(f, _)| *f);
    for (kind, q) in shapes {
        for frequency_hz in FREQUENCIES_HZ.into_iter().filter(|f| *f <= limit) {
            for step in -MAX_GAIN_STEPS..=MAX_GAIN_STEPS {
                let p = Peq { kind, frequency_hz, gain_db: f64::from(step) * GAIN_STEP_DB, q };
                let miss: f64 = left.iter().map(|(f, db)| (db - p.response_db(*f)).powi(2)).sum();
                if miss < found.0 - 1e-9 {
                    found = (miss, p);
                }
            }
        }
    }
    found.1
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHELF: Peq = Peq { kind: PeqKind::LowShelf, frequency_hz: 125.0, gain_db: 5.0, q: SHELF_Q };
    const BELL: Peq = Peq { kind: PeqKind::Bell, frequency_hz: 250.0, gain_db: -4.0, q: 1.4 };

    #[test]
    fn parameters_mean_what_the_notice_says() {
        assert!((SHELF.response_db(5.0) - 5.0).abs() < 0.05);
        assert!((SHELF.response_db(125.0) - 2.5).abs() < 1e-9);
        assert!((BELL.response_db(250.0) + 4.0).abs() < 1e-9);
        let edge = 250.0 * 2f64.powf(BELL.octaves() / 2.0);
        assert!((BELL.response_db(edge) + 2.0).abs() < 1e-9);
    }

    /// Les coefficients exportés donnent la réponse annoncée.
    #[test]
    fn biquads_match_the_response() {
        for p in [SHELF, BELL] {
            for rate in [48_000.0, 96_000.0] {
                let [b0, b1, b2, a1, a2] = p.biquad(rate);
                for f in [50.0, 125.0, 250.0, 400.0] {
                    let w = TAU * f / rate;
                    let size = |c0: f64, c1: f64, c2: f64| {
                        let re = c0 + c1 * w.cos() + c2 * (2.0 * w).cos();
                        let im = c1 * w.sin() + c2 * (2.0 * w).sin();
                        re * re + im * im
                    };
                    let db = 10.0 * (size(b0, b1, b2) / size(1.0, a1, a2)).log10();
                    assert!((db - p.response_db(f)).abs() < 0.02, "{p:?} {f} : {db}");
                }
            }
        }
    }

    #[test]
    fn a_curve_made_of_filters_is_found_again() {
        let made = [SHELF, BELL];
        let curve: Vec<_> = FREQUENCIES_HZ[2..15].iter().map(|&f| (f, response_db(&made, f))).collect();
        let found = fit(&curve);
        assert!(found.len() <= 2, "{found:?}");
        assert!(curve.iter().all(|(f, db)| (db - response_db(&found, *f)).abs() <= TOLERANCE_DB));
        assert!(fit(&[(100.0, 0.3), (200.0, -0.2)]).is_empty());
    }
}
