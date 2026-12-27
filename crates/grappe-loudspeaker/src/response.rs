//! Une réponse en fréquence, et de quoi la simplifier.

use serde::Serialize;

/// Une courbe prête à dessiner. Fréquences croissantes.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Response {
    pub frequencies_hz: Vec<f64>,
    pub levels_db: Vec<f64>,
    /// −180 à 180 degrés.
    pub phases_deg: Option<Vec<f64>>,
}

/// Amplitude complexe ; 0 dB vaut 1.
pub type Complex = [f32; 2];

pub fn complex(level_db: f64, phase_deg: f64) -> Complex {
    let (s, c) = phase_deg.to_radians().sin_cos();
    let a = 10f64.powf(level_db / 20.0);
    [(a * c) as f32, (a * s) as f32]
}

fn energy(z: &Complex) -> f64 {
    f64::from(z[0]).powi(2) + f64::from(z[1]).powi(2)
}

/// Indices des fréquences dans [low, high).
fn inside(hz: &[f32], low: f64, high: f64) -> std::ops::Range<usize> {
    let at = |f: f64| hz.partition_point(|x| f64::from(*x) < f);
    at(low)..at(high)
}

/// Une bande fractionnaire d'octave : les points à moyenner, ou les deux qui
/// l'encadrent quand la mesure est moins fine qu'elle.
pub enum Band {
    Mean(std::ops::Range<usize>),
    Between(usize, f64),
}

impl Band {
    /// `None` hors de la mesure.
    pub fn new(hz: &[f32], centre: f64, per_octave: f64) -> Option<Self> {
        let edge = 2f64.powf(0.5 / per_octave);
        let range = inside(hz, centre / edge, centre * edge);
        if !range.is_empty() {
            return Some(Band::Mean(range));
        }
        let i = hz.partition_point(|x| f64::from(*x) < centre);
        if i == 0 || i == hz.len() {
            return None;
        }
        let (a, b) = (f64::from(hz[i - 1]), f64::from(hz[i]));
        Some(Band::Between(i - 1, (centre / a).ln() / (b / a).ln()))
    }

    /// Niveau en énergie, dB. NaN si la position n'est pas mesurée.
    pub fn level_db(&self, spectrum: &[Complex]) -> f64 {
        let db = |e: f64| 10.0 * e.max(1e-30).log10();
        // `max` avalerait le NaN d'une position absente.
        if spectrum[0][0].is_nan() {
            return f64::NAN;
        }
        match self {
            Band::Mean(r) => db(spectrum[r.clone()].iter().map(energy).sum::<f64>() / r.len() as f64),
            Band::Between(i, t) => {
                let (a, b) = (db(energy(&spectrum[*i])), db(energy(&spectrum[i + 1])));
                a + t * (b - a)
            }
        }
    }
}

impl Band {
    /// Phase de la somme, degrés. Le trajet doit être retiré avant : sinon elle tourne dans la
    /// bande. NaN si la position n'est pas mesurée.
    pub fn phase_deg(&self, spectrum: &[Complex]) -> f64 {
        let plain = |z: &Complex| (f64::from(z[0]), f64::from(z[1]));
        let (re, im) = match self {
            Band::Mean(r) => spectrum[r.clone()].iter().map(plain).fold((0.0, 0.0), |a, z| (a.0 + z.0, a.1 + z.1)),
            Band::Between(i, t) => {
                let (a, b) = (plain(&spectrum[*i]), plain(&spectrum[i + 1]));
                (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1))
            }
        };
        if re.is_nan() { f64::NAN } else { im.atan2(re).to_degrees() }
    }
}

/// La courbe à dessiner : une FFT entasse des milliers de points dans les aigus,
/// on n'en garde qu'un par `1/per_octave` d'octave, moyenné. Sous cette finesse,
/// les points mesurés restent tels quels.
///
/// `delay_s` : temps de trajet retiré de la phase.
pub fn simplify(hz: &[f32], spectrum: &[Complex], phase: bool, per_octave: f64, delay_s: f64) -> Response {
    let step = 2f64.powf(1.0 / per_octave);
    let mut out = Response { frequencies_hz: vec![], levels_db: vec![], phases_deg: phase.then(Vec::new) };
    let mut start = 0;
    while start < hz.len() {
        let end = inside(hz, 0.0, f64::from(hz[start]) * step).end.max(start + 1);
        let n = (end - start) as f64;
        let mut sum = (0.0, 0.0, 0.0, 0.0);
        for (f, z) in hz[start..end].iter().zip(&spectrum[start..end]) {
            let f = f64::from(*f);
            let (s, c) = (std::f64::consts::TAU * f * delay_s).sin_cos();
            let (re, im) = (f64::from(z[0]), f64::from(z[1]));
            sum = (sum.0 + f, sum.1 + re * re + im * im, sum.2 + re * c - im * s, sum.3 + re * s + im * c);
        }
        out.frequencies_hz.push(sum.0 / n);
        out.levels_db.push(10.0 * (sum.1 / n).max(1e-30).log10());
        if let Some(p) = &mut out.phases_deg {
            p.push(sum.3.atan2(sum.2).to_degrees());
        }
        start = end;
    }
    out
}
