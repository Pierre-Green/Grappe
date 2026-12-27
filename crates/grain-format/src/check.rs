//! Ce que le schéma ne voit pas : références, dimensions des tableaux, cohérence. Et ce
//! qui manque : une donnée absente se signale, elle ne se remplace jamais.

use crate::npy::Kind;
use crate::Grain;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Le fichier se contredit : il est refusé.
    Error,
    /// Le fichier est valide, mais il lui manque quelque chose.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub severity: Severity,
    pub place: String,
    pub message: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} : {}", self.place, self.message)
    }
}

fn items(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn id(v: &Value) -> &str {
    v["id"].as_str().unwrap_or("")
}

struct Check<'a, R> {
    grain: &'a Grain<R>,
    used: BTreeSet<String>,
    out: Vec<Finding>,
}

/// Erreurs d'abord, puis données inconnues.
pub fn check<R>(grain: &Grain<R>) -> Vec<Finding> {
    let mut c = Check { grain, used: BTreeSet::new(), out: Vec::new() };
    c.element();
    c.other_files();
    for (name, _) in grain.files() {
        let expected = !matches!(name.split('/').next(), Some("manifest.json" | "element.json" | "docs"));
        if expected && !c.used.contains(name) {
            c.error(name, "rien ne désigne ce fichier");
        }
    }
    c.out.sort();
    c.out.dedup();
    c.out
}

impl<R> Check<'_, R> {
    fn push(&mut self, severity: Severity, place: &str, message: String) {
        self.out.push(Finding { severity, place: place.into(), message });
    }
    fn error(&mut self, place: &str, message: impl Into<String>) {
        self.push(Severity::Error, place, message.into());
    }
    /// Champs nuls ou absents.
    fn unknown(&mut self, place: &str, value: &Value, fields: &[&str]) {
        for field in fields.iter().filter(|f| value[**f].is_null()) {
            self.push(Severity::Unknown, place, format!("{field} inconnu"));
        }
    }
    fn unique(&mut self, place: &str, list: &Value) {
        let mut seen = BTreeSet::new();
        for name in items(list).map(id) {
            if !seen.insert(name) {
                self.error(place, format!("{name} est en double"));
            }
        }
    }
    fn json(&mut self, place: &str, path: &Value) -> Option<Value> {
        let path = path.as_str()?;
        self.used.insert(path.into());
        let found = self.grain.json(path).cloned();
        if found.is_none() {
            self.error(place, format!("{path} n'est pas dans l'archive"));
        }
        found
    }
    /// Un tableau cité : `kinds` admis, et sa forme si elle est connue (`None` : libre).
    fn array(&mut self, place: &str, path: &Value, kinds: &[Kind], shape: &[Option<u64>]) -> Option<Vec<u64>> {
        let path = path.as_str()?;
        self.used.insert(path.into());
        let Some(header) = self.grain.array(path).cloned() else {
            self.error(place, format!("{path} n'est pas dans l'archive"));
            return None;
        };
        if !kinds.contains(&header.kind) {
            self.error(place, format!("{path} : type {} inattendu", header.kind.code()));
        }
        let fits = header.shape.len() == shape.len() && header.shape.iter().zip(shape).all(|(d, s)| s.is_none_or(|s| s == *d));
        if !fits {
            let wanted: Vec<String> = shape.iter().map(|s| s.map_or("…".into(), |n| n.to_string())).collect();
            self.error(place, format!("{path} a la forme {:?}, attendu [{}]", header.shape, wanted.join(", ")));
            return None;
        }
        Some(header.shape)
    }
    fn rotation(&mut self, place: &str, q: &Value) {
        let norm = items(q).filter_map(Value::as_f64).map(|v| v * v).sum::<f64>().sqrt();
        if q.is_array() && (norm - 1.0).abs() > 1e-6 {
            self.error(place, format!("orientation_wxyz n'est pas normalisé (norme {norm})"));
        }
    }

    fn element(&mut self) {
        let (manifest, element) = (self.grain.manifest(), self.grain.element());
        for field in ["id", "synthetic"] {
            if manifest[field] != element[field] {
                self.error("manifest.json", format!("{field} diffère de celui d'element.json"));
            }
        }
        self.unknown("manifest.json", manifest, &["data_license"]);
        self.mechanical("mechanical", &element["mechanical"]);
        if let Some(file) = element["geometry"]["file"].as_str() {
            self.used.insert(file.into());
            if !self.grain.files().any(|(name, _)| name == file) {
                self.error("geometry", format!("{file} n'est pas dans l'archive"));
            }
            self.rotation("geometry", &element["geometry"]["orientation_wxyz"]);
        }

        let acoustic = &element["acoustic"];
        for (place, list) in [
            ("acoustic.sources", &acoustic["sources"]),
            ("acoustic.inputs", &acoustic["inputs"]),
            ("variants", &element["variants"]),
            ("interfaces", &element["interfaces"]),
        ] {
            self.unique(place, list);
        }
        for source in items(&acoustic["sources"]) {
            self.source(&format!("source {}", id(source)), source, acoustic);
            if source["balloons"].as_array().is_some_and(Vec::is_empty) {
                self.push(Severity::Unknown, &format!("source {}", id(source)), "aucun ballon : elle ne peut pas rayonner".into());
            }
            self.unknown(&format!("source {}", id(source)), source, &["passive", "limits", "radiating_height_m"]);
        }
        for (name, context) in acoustic["contexts"].as_object().into_iter().flatten() {
            let place = format!("contexte {name}");
            self.unknown(&place, context, &[
                "distance_m", "rotation_center_m", "temperature_c", "humidity_pct", "pressure_pa", "removed_delay_s",
                "reference_voltage_v", "neighbours", "muted_drivers",
            ]);
        }
        for interface in items(&element["interfaces"]) {
            self.interface(interface);
        }
        self.variants(element);
    }

    fn mechanical(&mut self, place: &str, mechanical: &Value) {
        self.unknown(place, mechanical, &["mass_kg", "cog_m"]);
    }

    /// Champs communs à une source et à la retouche qu'en fait une variante.
    fn source(&mut self, place: &str, source: &Value, acoustic: &Value) {
        self.rotation(place, &source["orientation_wxyz"]);
        let inputs = &acoustic["inputs"];
        if let Some(input) = source["input"].as_str().filter(|_| inputs.is_array()) {
            if !items(inputs).any(|i| id(i) == input) {
                self.error(place, format!("entrée {input} non déclarée"));
            }
        }
        if let Some(filter) = self.json(place, &source["passive"]["file"]) {
            if filter["kind"] != "transfer_function" {
                self.error(place, "un passif se décrit par une fonction de transfert mesurée");
            }
        }
        self.json(place, &source["limits"]);
        for balloon in items(&source["balloons"]) {
            let file = balloon["file"].as_str().unwrap_or("");
            let context = balloon["context"].as_str().unwrap_or("");
            if acoustic["contexts"].get(context).is_none() {
                self.error(place, format!("contexte {context} non déclaré"));
            }
            self.unknown(file, balloon, &["grid", "frequencies", "calibration", "origin", "symmetry"]);
            let grid = &balloon["grid"];
            let directions = match grid["type"].as_str() {
                Some("polar") => {
                    let last = |axis: &str| {
                        let n = |f: &str| grid[format!("{axis}_{f}")].as_f64().unwrap_or(0.0);
                        n("start_deg") + n("step_deg") * (n("count") - 1.0)
                    };
                    if last("polar") > 180.0 + 1e-9 || last("roll") >= 360.0 {
                        self.error(file, "grille hors de la sphère (polar ≤ 180, roll < 360)");
                    }
                    grid["polar_count"].as_u64().zip(grid["roll_count"].as_u64()).and_then(|(a, b)| a.checked_mul(b))
                }
                Some(_) => self.array(place, &grid["file"], &[Kind::F64, Kind::F32], &[None, Some(2)]).map(|s| s[0]),
                None => None,
            };
            let axis = &balloon["frequencies"];
            let frequencies = match axis["type"].as_str() {
                Some("linear") => axis["count"].as_u64(),
                Some(_) => self.array(place, &axis["file"], &[Kind::F64, Kind::F32], &[None]).map(|s| s[0]),
                None => None,
            };
            self.array(place, &balloon["file"], &[Kind::Complex64], &[directions, frequencies]);
        }
    }

    fn interface(&mut self, interface: &Value) {
        let place = format!("interface {}", id(interface));
        self.rotation(&place, &interface["frame"]["orientation_wxyz"]);
        self.angles(&place, &interface["allowed_splay_deg"]);
        self.unknown(&place, interface, &["allowed_splay_deg", "working_load_n"]);
        let (kind, version) = (&interface["type"], &interface["type_version"]);
        let path = format!("interfaces/{}.v{version}.json", kind.as_str().unwrap_or(""));
        let Some(definition) = self.json(&place, &path.clone().into()) else { return };
        if &definition["type"] != kind || &definition["type_version"] != version {
            self.error(&path, "type ou version différents de ceux de son nom");
        }
        if definition["joint_model"].is_null() {
            self.push(Severity::Unknown, &path, "aucun modèle de calcul : charges non vérifiées".into());
        }
    }

    fn angles(&mut self, place: &str, angles: &Value) {
        if let (Some(min), Some(max)) = (angles["min"].as_f64(), angles["max"].as_f64()) {
            if min > max {
                self.error(place, "plage d'angles à l'envers");
            }
        }
    }

    fn variants(&mut self, element: &Value) {
        let acoustic = &element["acoustic"];
        let mut names = BTreeSet::new();
        for variant in items(&element["variants"]) {
            let place = format!("variante {}", id(variant));
            for name in items(&variant["aliases"]).filter_map(Value::as_str) {
                if !names.insert(name.to_string()) {
                    self.error(&place, format!("ancien identifiant {name} en double"));
                }
            }
            let has_source = |name: &str| items(&acoustic["sources"]).any(|s| id(s) == name);
            for removed in items(&variant["remove_sources"]).filter_map(Value::as_str) {
                if !has_source(removed) {
                    self.error(&place, format!("retire la source {removed}, qui n'existe pas"));
                }
            }
            for source in items(&variant["modify_sources"]) {
                if !has_source(id(source)) {
                    self.error(&place, format!("modifie la source {}, qui n'existe pas", id(source)));
                }
                self.source(&format!("{place}, source {}", id(source)), source, acoustic);
            }
            self.unique(&place, &variant["modify_sources"]);
            self.unique(&place, &variant["modify_interfaces"]);
            for interface in items(&variant["modify_interfaces"]) {
                if !items(&element["interfaces"]).any(|i| id(i) == id(interface)) {
                    self.error(&place, format!("modifie l'interface {}, qui n'existe pas", id(interface)));
                }
                self.angles(&place, &interface["allowed_splay_deg"]);
            }
            let removes = items(&variant["remove_sources"]).next().is_some();
            if variant.get("mechanical").is_some() {
                self.mechanical(&place, &variant["mechanical"]);
            } else if removes {
                self.push(Severity::Unknown, &place, "retire une source sans donner sa masse : masse inconnue".into());
            }
        }
        for path in items(&acoustic["corrections"]) {
            let Some(correction) = self.json("acoustic.corrections", path) else { continue };
            let place = path.as_str().unwrap_or("");
            for source in items(&correction["sources"]).filter_map(Value::as_str) {
                if !items(&acoustic["sources"]).any(|s| id(s) == source) {
                    self.error(place, format!("source {source} inconnue"));
                }
            }
            let model = &correction["model"];
            if model["kind"] == "ratio_table" {
                let axes: Vec<Option<u64>> =
                    items(&model["axes"]).map(|a| a["values"].as_array().map(|v| v.len() as u64)).collect();
                let directions = self.array(place, &model["grid"], &[Kind::F64, Kind::F32], &[None, Some(2)]).map(|s| s[0]);
                // Par direction : une dimension de plus, en tête.
                let shape = if model["grid"].is_null() { axes } else { [vec![directions], axes].concat() };
                self.array(place, &model["values"], &[Kind::Complex64], &shape);
            }
            for session in items(&correction["validation"]["holdout_sessions"]) {
                if let Some(s) = self.json(place, session) {
                    if s["role"] != "holdout" {
                        self.error(place, format!("{session} n'a pas été mise de côté : elle ne valide rien"));
                    }
                }
            }
        }
        for path in items(&acoustic["sessions"]) {
            self.json("acoustic.sessions", path);
        }
    }

    /// Les références que portent les filtres et les sessions.
    fn other_files(&mut self) {
        let grain = self.grain;
        for (path, _) in grain.files() {
            let Some(value) = grain.json(path) else { continue };
            let real = &[Kind::F64, Kind::F32][..];
            match path.split('/').next() {
                Some("filters") => {
                    self.array(path, &value["taps"], &[Kind::F64], &[None]);
                    let n = self.array(path, &value["frequencies"], real, &[None]).map(|s| s[0]);
                    self.array(path, &value["values"], &[Kind::Complex64], &[n]);
                }
                Some("sessions") => {
                    let n = self.array(path, &value["frequencies"], real, &[None]).map(|s| s[0]);
                    for drive in items(&value["drive"]) {
                        self.json(path, &drive["filter"]);
                    }
                    for microphone in items(&value["microphones"]) {
                        self.array(path, &microphone["values"], &[Kind::Complex64], &[n]);
                    }
                    for element in items(&value["elements"]) {
                        self.rotation(path, &element["orientation_wxyz"]);
                    }
                }
                _ => {}
            }
        }
    }
}
