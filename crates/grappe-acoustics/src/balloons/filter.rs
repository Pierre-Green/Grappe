//! La réponse complexe d'un filtre du format Grain : cellules, FIR, ou fonction de
//! transfert mesurée (un passif chargé par son haut-parleur).

use super::balloon::at_frequency;
use super::Complex;
use grain_format::npy;
use serde_json::Value;
use std::f64::consts::TAU;

#[derive(Clone, Debug, PartialEq)]
pub enum Filter {
    /// `[b0, b1, b2, a1, a2]`, a0 = 1.
    Biquads { sample_rate_hz: f64, gain: f64, delay_s: f64, sections: Vec<[f64; 5]> },
    Fir { sample_rate_hz: f64, taps: Vec<f64> },
    Transfer { frequencies: Vec<f64>, values: Vec<Complex> },
}

impl Filter {
    /// `read` donne un tableau cité par le filtre.
    pub fn parse(value: &Value, mut read: impl FnMut(&str) -> Result<Vec<u8>, String>) -> Result<Self, String> {
        let number = |v: &Value, field: &str| v[field].as_f64().ok_or_else(|| format!("filtre : {field} manque"));
        let mut array = |field: &str| read(value[field].as_str().ok_or_else(|| format!("filtre : {field} manque"))?);
        Ok(match value["kind"].as_str() {
            Some("biquads") => Filter::Biquads {
                sample_rate_hz: number(value, "sample_rate_hz")?,
                gain: value["gain"].as_f64().unwrap_or(1.0),
                delay_s: value["delay_s"].as_f64().unwrap_or(0.0),
                sections: value["sections"].as_array().into_iter().flatten().map(|s| {
                    Ok([number(s, "b0")?, number(s, "b1")?, number(s, "b2")?, number(s, "a1")?, number(s, "a2")?])
                }).collect::<Result<_, String>>()?,
            },
            Some("fir") => Filter::Fir { sample_rate_hz: number(value, "sample_rate_hz")?, taps: npy::read_real(&array("taps")?)?.1 },
            Some("transfer_function") => {
                let (_, frequencies) = npy::read_real(&array("frequencies")?)?;
                let (_, values) = npy::read_complex(&array("values")?)?;
                if frequencies.is_empty() || frequencies.len() != values.len() || !frequencies.windows(2).all(|w| w[0] < w[1]) {
                    return Err("filtre : fréquences et valeurs incohérentes".into());
                }
                let values = values.iter().map(|v| Complex::new(v[0] as f64, v[1] as f64)).collect();
                Filter::Transfer { frequencies, values }
            }
            other => return Err(format!("filtre : type {other:?} inconnu")),
        })
    }

    /// `None` : hors de ce qui est mesuré, ou au-delà de la moitié de l'échantillonnage.
    pub fn response(&self, f: f64) -> Option<Complex> {
        let below = |rate: f64| f <= rate / 2.0;
        match self {
            Filter::Biquads { sample_rate_hz, gain, delay_s, sections } => below(*sample_rate_hz).then(|| {
                let z = Complex::from_polar(1.0, -TAU * f / sample_rate_hz);
                sections.iter().fold(Complex::from_polar(*gain, -TAU * f * delay_s), |h, [b0, b1, b2, a1, a2]| {
                    h * (b0 + z * (b1 + z * b2)) / (1.0 + z * (a1 + z * a2))
                })
            }),
            Filter::Fir { sample_rate_hz, taps } => below(*sample_rate_hz).then(|| {
                let z = Complex::from_polar(1.0, -TAU * f / sample_rate_hz);
                taps.iter().rev().fold(Complex::ZERO, |h, tap| h * z + tap)
            }),
            Filter::Transfer { frequencies, values } => {
                let inside = f >= frequencies[0] * (1.0 - 1e-9) && f <= frequencies[frequencies.len() - 1] * (1.0 + 1e-9);
                inside.then(|| at_frequency(frequencies, values, f))
            }
        }
    }
}
