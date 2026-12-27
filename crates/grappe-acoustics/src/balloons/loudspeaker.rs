//! Les sources d'une variante d'un `.grain`, prêtes à jouer aux fréquences du calcul.

use super::balloon::{Balloon, Capture, Grid, Raw, Symmetry};
use super::filter::Filter;
use super::{Atmosphere, Complex};
use glam::{DQuat, DVec3};
use grain_format::{check, npy, Grain, Severity};
use serde_json::Value;
use std::io::{Read, Seek};

#[derive(Clone, Debug)]
pub struct Source {
    pub id: String,
    pub input: String,
    /// Dans le repère de l'élément.
    pub position: DVec3,
    pub orientation: DQuat,
    pub polarity: f64,
    /// Bande où la source joue, déclarée par son auteur. `None` : partout.
    pub band_hz: Option<[f64; 2]>,
    /// Plus grande dimension rayonnante, m. `None` : inconnue.
    pub size_m: Option<f64>,
    /// Tension aux bornes / tension d'entrée, par fréquence. `None` : inconnue.
    pub passive: Vec<Option<Complex>>,
    pub balloon: Balloon,
}

impl Source {
    pub fn plays(&self, f: f64) -> bool {
        self.band_hz.is_none_or(|[low, high]| (low..=high).contains(&f))
    }
    /// Fréquence jusqu'où `range_m` est en champ lointain : `2D²/λ < R`.
    pub fn far_field_hz(&self, range_m: f64, speed: f64) -> Option<f64> {
        let limit = range_m * speed / (2.0 * self.size_m? * self.size_m?);
        // Au-dessus de sa bande, la source se tait : plus rien à limiter.
        Some(if self.band_hz.is_some_and(|[_, high]| limit >= high) { f64::INFINITY } else { limit })
    }
}

#[derive(Clone, Debug)]
pub struct Loudspeaker {
    pub id: String,
    pub variant: Option<String>,
    /// Empreinte du `.grain`.
    pub fingerprint: String,
    pub synthetic: bool,
    /// Faux : seuls les écarts de niveau ont un sens.
    pub absolute: bool,
    pub sources: Vec<Source>,
    /// Ce que le calcul suppose, ou ne sait pas.
    pub notes: Vec<String>,
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn numbers<const N: usize>(v: &Value) -> Option<[f64; N]> {
    let v: Vec<f64> = v.as_array()?.iter().filter_map(Value::as_f64).collect();
    v.try_into().ok()
}

fn vector(v: &Value) -> Option<DVec3> {
    numbers(v).map(DVec3::from_array)
}

/// `[w, x, y, z]`, comme dans les fichiers.
pub fn rotation(q: [f64; 4]) -> DQuat {
    DQuat::from_xyzw(q[1], q[2], q[3], q[0]).normalize()
}

impl Loudspeaker {
    /// `variant` : identifiant ou ancien nom. Obligatoire si l'élément en a.
    pub fn load<R: Read + Seek>(grain: &mut Grain<R>, variant: Option<&str>, frequencies: &[f64]) -> Result<Self, String> {
        if let Some(error) = check(grain).into_iter().find(|f| f.severity == Severity::Error) {
            return Err(error.to_string());
        }
        let element = grain.element().clone();
        let id = element["id"].as_str().unwrap_or_default().to_string();
        let failed = |e: String| format!("{id} : {e}");
        let (variant, sources) = select(&element, variant).map_err(failed)?;
        if sources.is_empty() {
            return Err(failed("aucune source acoustique".into()));
        }
        let mut out = Self {
            fingerprint: grain.fingerprint(),
            synthetic: element["synthetic"] == true,
            absolute: true,
            sources: Vec::new(),
            notes: Vec::new(),
            variant,
            id: id.clone(),
        };
        if list(&element["acoustic"]["corrections"]).next().is_some() {
            out.notes.push(format!("{id} : corrections présentes, non appliquées"));
        }
        out.notes.push(format!("{id} : sources additionnées sans effet des voisines"));
        for source in &sources {
            let name = source["id"].as_str().unwrap_or_default();
            let loaded = out.source(grain, &element["acoustic"]["contexts"], source, frequencies);
            let loaded = loaded.map_err(|e| format!("{id}, source {name} : {e}"))?;
            out.sources.push(loaded);
        }
        Ok(out)
    }

    fn source<R: Read + Seek>(&mut self, grain: &mut Grain<R>, contexts: &Value, source: &Value, frequencies: &[f64]) -> Result<Source, String> {
        let id = source["id"].as_str().unwrap_or_default().to_string();
        let place = format!("{}, source {id}", self.id);
        let position = vector(&source["position_m"]).ok_or("position inconnue")?;
        let orientation = rotation(numbers(&source["orientation_wxyz"]).ok_or("orientation inconnue")?);

        let passive = match source["passive"]["kind"].as_str() {
            Some("none") => vec![Some(Complex::ONE); frequencies.len()],
            Some("measured") => {
                let path = source["passive"]["file"].as_str().unwrap_or_default();
                let value = grain.json(path).ok_or_else(|| format!("{path} manque"))?.clone();
                let filter = Filter::parse(&value, |p| grain.read(p))?;
                frequencies.iter().map(|f| filter.response(*f)).collect()
            }
            _ => return Err("filtre passif inconnu : la tension aux bornes ne se calcule pas".into()),
        };

        // Sans modèle de voisinage : le ballon relevé seul.
        let balloons: Vec<&Value> = list(&source["balloons"]).collect();
        let context = |b: &Value| &contexts[b["context"].as_str().unwrap_or_default()];
        let alone: Vec<&&Value> = balloons.iter().filter(|b| context(b)["neighbours"].as_array().is_some_and(Vec::is_empty)).collect();
        let balloon = match (&alone[..], &balloons[..]) {
            ([one], _) => **one,
            ([], [one]) => {
                self.notes.push(format!("{place} : ballon relevé avec des voisines, ou sans qu'on le sache"));
                *one
            }
            ([], []) => return Err("aucun ballon".into()),
            _ => return Err("plusieurs ballons possibles, aucun ne s'impose".into()),
        };
        if balloon["calibration"] != "absolute" {
            self.absolute = false;
            self.notes.push(format!("{place} : ballon sans niveau absolu"));
        }

        let sizes = [&source["radiating_height_m"], &source["radiating_width_m"]].map(Value::as_f64);
        let size_m = sizes[0].zip(sizes[1]).map(|(a, b)| a.max(b));
        if size_m.is_none() {
            self.notes.push(format!("{place} : dimensions inconnues, limite de champ lointain non vérifiée"));
        }
        let (loaded, capture_limit) = read_balloon(grain, balloon, context(balloon), position, orientation, frequencies, size_m)?;
        if let Some(f) = capture_limit {
            self.notes.push(format!("{place} : ballon relevé hors du champ lointain au-dessus de {f:.0} Hz"));
        }
        if let Some(f) = loaded.too_coarse_from_hz {
            self.notes.push(format!("{place} : grille de mesure trop large à partir de {f:.0} Hz"));
        }
        Ok(Source {
            input: source["input"].as_str().unwrap_or_default().to_string(),
            polarity: source["polarity"].as_f64().unwrap_or(1.0),
            band_hz: numbers(&source["band_hz"]),
            id, position, orientation, size_m, passive,
            balloon: loaded,
        })
    }
}

/// Les sources d'une variante, retouches comprises.
fn select(element: &Value, wanted: Option<&str>) -> Result<(Option<String>, Vec<Value>), String> {
    let mut sources: Vec<Value> = list(&element["acoustic"]["sources"]).cloned().collect();
    let variants: Vec<&Value> = list(&element["variants"]).collect();
    let names = || variants.iter().filter_map(|v| v["id"].as_str()).collect::<Vec<_>>().join(", ");
    let Some(wanted) = wanted else {
        return if variants.is_empty() { Ok((None, sources)) } else { Err(format!("choisir une variante parmi : {}", names())) };
    };
    let variant = variants.iter().find(|v| v["id"] == wanted || list(&v["aliases"]).any(|a| a == wanted));
    let variant = variant.ok_or_else(|| format!("variante {wanted} inconnue, choisir parmi : {}", names()))?;
    sources.retain(|s| !list(&variant["remove_sources"]).any(|r| *r == s["id"]));
    for change in list(&variant["modify_sources"]) {
        if let Some(source) = sources.iter_mut().find(|s| s["id"] == change["id"]) {
            for (key, value) in change.as_object().into_iter().flatten() {
                source[key] = value.clone();
            }
        }
    }
    Ok((variant["id"].as_str().map(String::from), sources))
}

/// Le ballon, et la fréquence au-delà de laquelle son relevé n'était plus en champ lointain.
fn read_balloon<R: Read + Seek>(
    grain: &mut Grain<R>,
    balloon: &Value,
    context: &Value,
    position: DVec3,
    orientation: DQuat,
    frequencies: &[f64],
    size_m: Option<f64>,
) -> Result<(Balloon, Option<f64>), String> {
    let missing = |what: &str| format!("ballon inutilisable, {what} inconnu(e)");
    let grid = &balloon["grid"];
    let grid = match grid["type"].as_str() {
        Some("polar") => {
            let n = |f: &str| grid[f].as_f64().ok_or_else(|| missing(f));
            let count = |f: &str| n(f).map(|v| v as usize);
            Grid {
                polar_start: n("polar_start_deg")?, polar_step: n("polar_step_deg")?, polar_count: count("polar_count")?,
                roll_start: n("roll_start_deg")?, roll_step: n("roll_step_deg")?, roll_count: count("roll_count")?,
            }
        }
        Some(_) => return Err("liste libre de directions : pas encore prise en charge".into()),
        None => return Err(missing("grille")),
    };
    let axis = &balloon["frequencies"];
    let measured: Vec<f64> = match axis["type"].as_str() {
        Some("linear") => {
            let n = |f: &str| axis[f].as_f64().ok_or_else(|| missing(f));
            let (start, step, count) = (n("start_hz")?, n("step_hz")?, n("count")? as usize);
            (0..count).map(|i| start + i as f64 * step).collect()
        }
        Some(_) => npy::read_real(&grain.read(axis["file"].as_str().unwrap_or_default())?)?.1,
        None => return Err(missing("axe des fréquences")),
    };
    let symmetry = match balloon["symmetry"].as_str() {
        Some("none") => Symmetry::None,
        Some("left_right") => Symmetry::LeftRight,
        Some("top_bottom") => Symmetry::TopBottom,
        Some("quarter") => Symmetry::Quarter,
        Some("axial") => Symmetry::Axial,
        _ => return Err(missing("symétrie")),
    };

    let need = |field: &str| context[field].as_f64().ok_or_else(|| missing(field));
    let center = vector(&context["rotation_center_m"]).ok_or_else(|| missing("centre de rotation"))?;
    let center = orientation.inverse() * (center - position);
    let temperature_c = need("temperature_c")?;
    let far = context["far_field"] == true;
    let (capture, atmosphere) = if far {
        (Capture::FarField { center }, Atmosphere { temperature_c, ..Atmosphere::default() })
    } else {
        let capture = Capture::Sphere { center, distance_m: need("distance_m")?, removed_delay_s: need("removed_delay_s")? };
        (capture, Atmosphere { temperature_c, humidity_pct: need("humidity_pct")?, pressure_kpa: need("pressure_pa")? / 1000.0 })
    };
    atmosphere.check()?;
    let speed = atmosphere.speed_of_sound();
    let absorption: Vec<f64> = measured.iter().map(|f| if far { 0.0 } else { atmosphere.absorption_db_per_m(*f) }).collect();

    let (_, values) = npy::read_complex(&grain.read(balloon["file"].as_str().unwrap_or_default())?)?;
    let mut loaded = Balloon::new(&Raw { grid, symmetry, capture, speed, frequencies: &measured, absorption: &absorption, values: &values }, frequencies)?;
    if let Some([low, high]) = numbers::<2>(&balloon["valid_band_hz"]) {
        loaded.covered.iter_mut().zip(frequencies).for_each(|(ok, f)| *ok &= (low..=high).contains(f));
    }
    let limit = match capture {
        Capture::Sphere { distance_m, .. } => size_m.map(|d| distance_m * speed / (2.0 * d * d)),
        Capture::FarField { .. } => None,
    };
    let highest = frequencies.iter().copied().fold(0.0, f64::max);
    Ok((loaded, limit.filter(|f| *f < highest)))
}
