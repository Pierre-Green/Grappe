//! Une scène en JSON, calculée et écrite en CSV. Voir `docs/commande-predict.md`.

use glam::DVec3;
use grain_format::Grain;
use grappe_acoustics::balloons::filter::Filter;
use grappe_acoustics::balloons::loudspeaker::rotation;
use grappe_acoustics::balloons::{level_db, Air, Atmosphere, Drive, Field, Loudspeaker};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    atmosphere: AirFile,
    frequencies: Frequencies,
    elements: Vec<Element>,
    points: Vec<Point>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AirFile {
    temperature_c: f64,
    humidity_pct: f64,
    pressure_pa: f64,
    #[serde(default = "yes")]
    absorption: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Frequencies {
    List(Vec<f64>),
    /// Fractions d'octave en base 10, calées sur 1 kHz.
    Series { per_octave: u32, from_hz: f64, to_hz: f64 },
}

impl Frequencies {
    fn values(&self) -> Result<Vec<f64>, String> {
        let out = match self {
            Frequencies::List(list) => list.clone(),
            Frequencies::Series { per_octave, from_hz, to_hz } => {
                if *per_octave == 0 || *per_octave > 96 || !(*from_hz > 0.0 && from_hz <= to_hz && *to_hz <= 1e5) {
                    return Err("fréquences : série invalide".into());
                }
                // Une octave vaut 3/10 de décade : les tiers d'octave normalisés.
                let steps = *per_octave as f64 / 0.3;
                let index = |f: f64| (f / 1000.0).log10() * steps;
                let (first, last) = ((index(*from_hz) - 1e-6).ceil() as i64, (index(*to_hz) + 1e-6).floor() as i64);
                (first..=last).map(|i| 1000.0 * 10f64.powf(i as f64 / steps)).collect()
            }
        };
        if out.is_empty() || !out.iter().all(|f| f.is_finite() && *f > 0.0) {
            return Err("fréquences : aucune, ou négatives".into());
        }
        Ok(out)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Element {
    id: String,
    /// Chemin du `.grain`, depuis le dossier de la scène.
    grain: String,
    variant: Option<String>,
    position_m: [f64; 3],
    orientation_wxyz: [f64; 4],
    inputs: BTreeMap<String, Input>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    voltage_v: f64,
    #[serde(default)]
    gain_db: f64,
    #[serde(default)]
    delay_s: f64,
    #[serde(default)]
    inverted: bool,
    /// Filtres au format Grain, tableaux cherchés depuis le dossier de la scène.
    #[serde(default)]
    filters: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Point {
    id: String,
    position_m: [f64; 3],
}

/// Le tableau, et de quoi savoir d'où il sort.
pub struct Prediction {
    pub csv: String,
    pub report: Value,
}

pub fn predict(scene: &Path) -> Result<Prediction, String> {
    let raw = fs::read(scene).map_err(|e| format!("{} : {e}", scene.display()))?;
    let folder = scene.parent().unwrap_or(Path::new("."));
    let scene: Scene = serde_json::from_slice(&raw).map_err(|e| format!("scène illisible : {e}"))?;
    let frequencies = scene.frequencies.values()?;
    let a = &scene.atmosphere;
    let atmosphere = Atmosphere { temperature_c: a.temperature_c, humidity_pct: a.humidity_pct, pressure_kpa: a.pressure_pa / 1000.0 };
    atmosphere.check()?;
    let air = Air { atmosphere, absorption: a.absorption };

    // Douze boîtes identiques : un seul ballon en mémoire.
    let mut speakers: BTreeMap<(&str, Option<&str>), Loudspeaker> = BTreeMap::new();
    for e in &scene.elements {
        let key = (e.grain.as_str(), e.variant.as_deref());
        if !speakers.contains_key(&key) {
            let path = folder.join(&e.grain);
            let file = File::open(&path).map_err(|e| format!("{} : {e}", path.display()))?;
            let mut grain = Grain::open(BufReader::new(file)).map_err(|m| format!("{} : {m}", e.grain))?;
            speakers.insert(key, Loudspeaker::load(&mut grain, key.1, &frequencies)?);
        }
    }

    let mut field = Field::new(&frequencies, air);
    for e in &scene.elements {
        let failed = |m: String| format!("élément {} : {m}", e.id);
        let norm = e.orientation_wxyz.iter().map(|v| v * v).sum::<f64>().sqrt();
        if (norm - 1.0).abs() > 1e-6 {
            return Err(failed(format!("orientation_wxyz n'est pas normalisé (norme {norm})")));
        }
        let speaker = &speakers[&(e.grain.as_str(), e.variant.as_deref())];
        if let Some(name) = e.inputs.keys().find(|k| !speaker.sources.iter().any(|s| s.input == **k)) {
            return Err(failed(format!("aucune source n'écoute l'entrée {name}")));
        }
        let drive = |name: &str| -> Result<Drive, String> {
            // Un réglage oublié ne doit passer ni pour zéro, ni pour un volt.
            let input = e.inputs.get(name).ok_or_else(|| format!("entrée {name} sans réglage (voltage_v à 0 pour la couper)"))?;
            let read = |p: &str| fs::read(folder.join(p)).map_err(|e| format!("{p} : {e}"));
            let filters = input.filters.iter().map(|f| Filter::parse(f, read)).collect::<Result<_, _>>()?;
            Ok(Drive { voltage_v: input.voltage_v, gain_db: input.gain_db, delay_s: input.delay_s, inverted: input.inverted, filters })
        };
        field.place(speaker, DVec3::from_array(e.position_m), rotation(e.orientation_wxyz), drive).map_err(failed)?;
    }

    let points: Vec<DVec3> = scene.points.iter().map(|p| DVec3::from_array(p.position_m)).collect();
    let results = field.pressures(&points);
    let absolute = speakers.values().all(|s| s.absolute);
    let synthetic = speakers.values().any(|s| s.synthetic);

    let level = if absolute { "level_db_spl" } else { "level_db_relative" };
    let mut csv = format!("point,x_m,y_m,z_m,frequency_hz,{level},phase_deg,pressure_re_pa,pressure_im_pa,far_field\n");
    let (mut unknown, mut near) = (0, 0);
    for (point, result) in scene.points.iter().zip(&results) {
        let [x, y, z] = point.position_m;
        // Un nom vient de l'utilisateur : guillemets selon la RFC 4180.
        let id = if point.id.contains([',', '"', '\n', '\r']) { format!("\"{}\"", point.id.replace('"', "\"\"")) } else { point.id.clone() };
        for (f, p) in frequencies.iter().zip(&result.pressure) {
            let far = result.far_field_up_to_hz.map(|limit| *f <= limit);
            near += usize::from(far == Some(false));
            let _ = write!(csv, "{id},{x},{y},{z},{f:.3},");
            match p {
                Some(p) if p.norm() > 0.0 => {
                    let _ = write!(csv, "{:.4},{:.3},{:e},{:e},", level_db(*p), p.arg().to_degrees(), p.re, p.im);
                }
                // Silence connu : pression nulle, niveau sans valeur.
                Some(_) => csv.push_str(",,0,0,"),
                None => {
                    unknown += 1;
                    csv.push_str(",,,,");
                }
            }
            csv.push_str(match far {
                Some(true) => "yes\n",
                Some(false) => "no\n",
                None => "unknown\n",
            });
        }
    }

    let mut notes: Vec<&String> = speakers.values().flat_map(|s| &s.notes).collect();
    notes.dedup();
    let report = json!({
        "engine": concat!("grappe ", env!("CARGO_PKG_VERSION")),
        "synthetic": synthetic,
        "absolute_level": absolute,
        "speed_of_sound_m_s": air.speed(),
        "air_absorption": air.absorption,
        "elements": speakers.iter().map(|((path, _), s)| json!({"grain": path, "id": s.id, "variant": s.variant, "content_sha256": s.fingerprint})).collect::<Vec<_>>(),
        "values": points.len() * frequencies.len(),
        "unknown_values": unknown,
        "values_too_close": near,
        "coupling_model": "none",
        "notes": notes,
    });
    Ok(Prediction { csv, report })
}
