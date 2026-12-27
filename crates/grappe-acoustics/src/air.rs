//! Propagation dans l'air : célérité et absorption atmosphérique selon
//! ISO 9613-1:1993 (équations 3 à 6 et annexe B pour la vapeur d'eau).

use serde::{Deserialize, Serialize};

const REFERENCE_PRESSURE_KPA: f64 = 101.325;
const REFERENCE_TEMPERATURE_K: f64 = 293.15;
/// Point triple de l'eau, K.
const TRIPLE_POINT_K: f64 = 273.16;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Atmosphere {
    pub temperature_c: f64,
    /// Humidité relative, %.
    pub humidity_pct: f64,
    pub pressure_kpa: f64,
}

impl Default for Atmosphere {
    fn default() -> Self {
        Self { temperature_c: 20.0, humidity_pct: 50.0, pressure_kpa: REFERENCE_PRESSURE_KPA }
    }
}

impl Atmosphere {
    fn temperature_k(&self) -> f64 {
        self.temperature_c + 273.15
    }

    /// Célérité, m/s (ISO 9613-1, eq. A.5).
    pub fn speed_of_sound(&self) -> f64 {
        343.2 * (self.temperature_k() / REFERENCE_TEMPERATURE_K).sqrt()
    }

    /// Absorption en dB **par mètre** à la fréquence pure donnée.
    pub fn absorption_db_per_m(&self, frequency_hz: f64) -> f64 {
        let t = self.temperature_k();
        let t_rel = t / REFERENCE_TEMPERATURE_K;
        let p_rel = self.pressure_kpa / REFERENCE_PRESSURE_KPA;
        let f2 = frequency_hz * frequency_hz;

        // Concentration molaire de vapeur d'eau, %.
        let saturation = 10f64.powf(-6.8346 * (TRIPLE_POINT_K / t).powf(1.261) + 4.6151);
        let h = self.humidity_pct * saturation / p_rel;

        // Fréquences de relaxation de l'oxygène et de l'azote.
        let fr_o = p_rel * (24.0 + 4.04e4 * h * (0.02 + h) / (0.391 + h));
        let fr_n = p_rel
            * t_rel.powf(-0.5)
            * (9.0 + 280.0 * h * (-4.170 * (t_rel.powf(-1.0 / 3.0) - 1.0)).exp());

        8.686
            * f2
            * (1.84e-11 / p_rel * t_rel.sqrt()
                + t_rel.powf(-2.5)
                    * (0.01275 * (-2239.1 / t).exp() / (fr_o + f2 / fr_o)
                        + 0.1068 * (-3352.0 / t).exp() / (fr_n + f2 / fr_n)))
    }

    pub fn check(&self) -> Result<(), String> {
        let ok = (-20.0..=50.0).contains(&self.temperature_c)
            && (5.0..=100.0).contains(&self.humidity_pct)
            && (60.0..=110.0).contains(&self.pressure_kpa);
        ok.then_some(()).ok_or_else(|| {
            "atmosphère hors domaine : −20 à 50 °C, 5 à 100 % d'humidité, 60 à 110 kPa".into()
        })
    }
}
