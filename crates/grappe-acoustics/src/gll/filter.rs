//! Les filtres d'un préréglage. Une enceinte à plusieurs voies n'est juste qu'avec eux : ce
//! sont eux qui font le raccord entre ses sources.

use super::raw::Reader;
use super::Complex;
use std::f64::consts::{PI, TAU};

/// Au-delà, une ligne d'un tableau n'est pas une mesure : le bas de la bande, non mesuré.
const ABSURD: f64 = 100.0;

pub struct Filter {
    inverted: bool,
    gain_db: f64,
    pub delay_s: f64,
    stages: Vec<Stage>,
}

enum Stage {
    Section(Section),
    /// Une réponse mesurée, à pas constant depuis 0 Hz.
    Table { step_hz: f64, values: Vec<Complex> },
    /// Un genre jamais vu dans une enceinte à plusieurs voies : rien n'a permis de le vérifier.
    Unknown,
}

#[derive(Clone, Copy)]
struct Section {
    kind: Kind,
    hz: f64,
    q: f64,
    gain_db: f64,
}

#[derive(Clone, Copy)]
enum Kind {
    LowPass(Slope),
    HighPass(Slope),
    AllPass1,
    AllPass2,
    Bell,
    LowShelf,
    HighShelf,
}

#[derive(Clone, Copy)]
enum Slope {
    Butterworth(u32),
    LinkwitzRiley(u32),
}

impl Slope {
    /// Passe-bas à la pulsation réduite `s` ; le passe-haut prend son inverse.
    fn at(self, s: Complex) -> Complex {
        match self {
            Slope::Butterworth(n) => {
                let pairs = (0..n / 2).map(|i| {
                    let damping = 2.0 * (PI * f64::from(2 * i + 1) / f64::from(2 * n)).sin();
                    1.0 / (1.0 + damping * s + s * s)
                });
                pairs.product::<Complex>() * if n % 2 == 1 { 1.0 / (1.0 + s) } else { Complex::new(1.0, 0.0) }
            }
            Slope::LinkwitzRiley(n) => Slope::Butterworth(n / 2).at(s).powu(2),
        }
    }
}

impl Section {
    fn at(&self, hz: f64) -> Complex {
        let s = Complex::new(0.0, hz / self.hz);
        let (q, a) = (self.q, 10f64.powf(self.gain_db / 40.0));
        match self.kind {
            Kind::LowPass(slope) => slope.at(s),
            Kind::HighPass(slope) => slope.at(1.0 / s),
            Kind::AllPass1 => (1.0 - s) / (1.0 + s),
            Kind::AllPass2 => (1.0 - s / q + s * s) / (1.0 + s / q + s * s),
            Kind::Bell => (1.0 + s * a / q + s * s) / (1.0 + s / (a * q) + s * s),
            Kind::LowShelf => (s + a) / (s + 1.0 / a),
            Kind::HighShelf => (1.0 + s * a) / (1.0 + s / a),
        }
    }
}

impl Filter {
    /// Les préréglages existent parfois en plusieurs réglages de couplage : le premier est le neutre.
    pub fn read(group: &mut Reader) -> Result<Option<Self>, String> {
        let Some(mut one) = group.list()?.into_iter().next() else { return Ok(None) };
        one.text()?;
        one.text()?;
        let mut f = one.chunk()?;
        f.take(8)?;
        let inverted = match f.u32()? {
            0 => false,
            1 => true,
            other => return Err(format!("polarité de code {other} inconnue")),
        };
        let (gain_db, delay_s) = (f.f64()?, f.f64()?);
        if !(-200.0..=200.0).contains(&gain_db) || !(-1.0..=1.0).contains(&delay_s) {
            return Err("gain ou retard d'un filtre illisible".into());
        }
        let mut all = f.chunk()?;
        let count = all.u32()?;
        let stages = (0..count).map(|_| Ok(match all.u32()? {
            1 => read_section(all.chunk()?)?,
            2 => read_table(all.chunk()?)?,
            _ => {
                all.chunk()?;
                Stage::Unknown
            }
        })).collect::<Result<_, String>>()?;
        Ok(Some(Self { inverted, gain_db, delay_s, stages }))
    }

    /// Tous ses étages sont-ils compris ?
    pub fn is_known(&self) -> bool {
        !self.stages.iter().any(|s| matches!(s, Stage::Unknown))
    }

    /// Retard compris. Un étage inconnu ne change rien.
    pub fn at(&self, hz: f64) -> Complex {
        let gain = 10f64.powf(self.gain_db / 20.0) * if self.inverted { -1.0 } else { 1.0 };
        let stages: Complex = self.stages.iter().map(|s| match s {
            Stage::Section(s) => s.at(hz),
            Stage::Table { step_hz, values } => between(values, hz / step_hz),
            Stage::Unknown => Complex::new(1.0, 0.0),
        }).product();
        stages * Complex::from_polar(1.0, -TAU * hz * self.delay_s) * gain
    }
}

fn between(values: &[Complex], at: f64) -> Complex {
    let low = (at as usize).min(values.len() - 2);
    let part = (at - low as f64).clamp(0.0, 1.0);
    values[low] * (1.0 - part) + values[low + 1] * part
}

fn read_section(mut stage: Reader) -> Result<Stage, String> {
    stage.chunk()?; // Son nom.
    let mut s = stage.chunk()?;
    let (kind, shape, order) = (s.u32()?, s.u32()?, s.u32()?);
    let hz = s.f64()?;
    let family = s.u32()?;
    s.f64()?;
    let (q, gain_db) = (s.f64()?, s.f64()?);
    if !(1.0..=100_000.0).contains(&hz) || !(0.0..=1000.0).contains(&q) || !(-100.0..=100.0).contains(&gain_db) {
        return Err("réglage d'un filtre illisible".into());
    }
    let slope = match (shape, family) {
        (0, 1) if (1..=8).contains(&order) => Some(Slope::Butterworth(order)),
        (1, 2) if [2, 4, 8].contains(&order) => Some(Slope::LinkwitzRiley(order)),
        _ => None,
    };
    let kind = match (kind, order) {
        (0, _) => slope.map(Kind::LowPass),
        (1, _) => slope.map(Kind::HighPass),
        (2, 1) => Some(Kind::AllPass1),
        (2, 2) if q > 0.0 => Some(Kind::AllPass2),
        (4, 2) if q > 0.0 => Some(Kind::Bell),
        (5, 1) => Some(Kind::LowShelf),
        (6, 1) => Some(Kind::HighShelf),
        _ => None,
    };
    Ok(kind.map_or(Stage::Unknown, |kind| Stage::Section(Section { kind, hz, q, gain_db })))
}

/// Les parties réelles, un entier, les parties imaginaires, puis la dernière fréquence.
fn read_table(mut stage: Reader) -> Result<Stage, String> {
    stage.chunk()?; // Son nom.
    let mut t = stage.chunk()?;
    if t.u32()? != 6 {
        return Ok(Stage::Unknown);
    }
    let count = t.u32()? as usize;
    if !(2..=1 << 20).contains(&count) {
        return Err("tableau d'un filtre illisible".into());
    }
    let numbers = |r: &mut Reader| -> Result<Vec<f64>, String> {
        let bytes = r.take(count * 8)?;
        Ok(bytes.chunks_exact(8).map(|b| f64::from_le_bytes(b.try_into().expect("huit octets"))).collect())
    };
    let real = numbers(&mut t)?;
    t.u32()?;
    let imaginary = numbers(&mut t)?;
    let step_hz = t.f64()? / (count - 1) as f64;
    let mut values: Vec<Complex> = real.into_iter().zip(imaginary).map(|(re, im)| Complex::new(re, im)).collect();
    // Faux si la valeur n'est pas un nombre.
    let sound = |v: &Complex| v.norm() <= ABSURD;
    let first = values.iter().position(sound).unwrap_or(values.len());
    if !(0.01..=1000.0).contains(&step_hz) || first == values.len() || !values[first..].iter().all(sound) {
        return Err("tableau d'un filtre illisible".into());
    }
    let held = values[first];
    values[..first].fill(held);
    Ok(Stage::Table { step_hz, values })
}
