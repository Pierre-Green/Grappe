//! Le rayonnement que décrit une fiche, calculé exactement : une bouche de guide y est une
//! ligne arquée, pas une suite de tranches. La prédiction ne s'en sert pas, elle ne lit que
//! des ballons. Il sert à les fabriquer (un relevé corrige son écart à ce modèle) et à
//! vérifier qu'ils le rendent.

use super::source::{band_response, crossover, Complex, Mouth, Pattern};
use glam::DVec3;

/// Distance minimale à une source élémentaire, m : évite la singularité 1/r.
const MIN_DISTANCE_M: f64 = 0.1;

/// Une fiche à une fréquence. Repère : centre de la face avant, x devant, y à gauche, z en haut.
pub struct Model {
    pattern: Pattern,
    /// Hauteur, puis recul derrière la face avant.
    elements: Vec<(f64, f64)>,
    wavenumber: f64,
    frequency_hz: f64,
    /// Ce que reçoit la voie dirigée (guide ou cône), bande utile et raccord compris.
    aimed: Complex,
    /// Ce que reçoit le grave omnidirectionnel d'une enceinte à guide.
    omni: Complex,
}

impl Model {
    pub fn new(pattern: Pattern, band_hz: Option<[f64; 2]>, frequency_hz: f64, speed: f64) -> Self {
        let elements = match pattern {
            Pattern::Guide(mouth) => {
                // Des points trop écartés gonflent le niveau loin de l'axe : 1,8 dB à 60° pour
                // 0,4 λ, moins de 0,03 dB ici.
                let step = 0.05 * speed / frequency_hz;
                let n = ((mouth.height_m / step).ceil() as usize).max(3);
                let place = |i: usize| mouth.point(((i as f64 + 0.5) / n as f64 - 0.5) * mouth.height_m);
                (0..n).map(place).collect()
            }
            Pattern::Cone { .. } | Pattern::Omni => vec![(0.0, 0.0)],
        };
        let band = band_hz.map_or(Complex { re: 1.0, im: 0.0 }, |b| band_response(b, frequency_hz));
        let [omni, aimed] = match pattern {
            Pattern::Guide(Mouth { omni_below_hz: Some(f), .. }) => crossover(f, frequency_hz).map(|way| way.times(band)),
            _ => [Complex::default(), band],
        };
        Self { pattern, elements, wavenumber: std::f64::consts::TAU * frequency_hz / speed, frequency_hz, aimed, omni }
    }

    /// Pression complexe, sans l'absorption de l'air. 1 = un front plan, dans l'axe, à 1 m.
    pub fn pressure(&self, point: DVec3) -> Complex {
        let attenuation = self.pattern.attenuation_db(point / point.length().max(1e-9), self.frequency_hz);
        let mut sum = Complex::default();
        // Le front recule à l'opposé de qui l'écoute (`Mouth::point`).
        let flat = point.x.hypot(point.y);
        for (along, back) in &self.elements {
            sum.add(self.wave((flat + back).hypot(point.z - along)));
        }
        let mut all = sum.times(self.aimed).scaled(10f64.powf(-attenuation / 20.0) / self.elements.len() as f64);
        all.add(self.wave(point.length()).times(self.omni));
        all
    }

    fn wave(&self, range: f64) -> Complex {
        let r = range.max(MIN_DISTANCE_M);
        let (s, c) = (self.wavenumber * r).sin_cos();
        Complex { re: c / r, im: -s / r }
    }
}
