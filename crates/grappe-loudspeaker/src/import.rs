//! Lire les mesures d'autres logiciels, un fichier ou quelques milliers.
//!
//! - **Texte en colonnes** (FRD, REW, ARTA, exports CSV) : fréquence, niveau dB et,
//!   si elle y est, phase en degrés ;
//! - **VACS** (« VACS_Data_Text ») : amplitude et phase, une courbe par angle.
//!
//! Les angles sont dans les noms : « grave_P010_R045.frd ». Chaque nombre du nom
//! devient une colonne, et l'utilisateur dit laquelle est quel angle ; `guess` lui
//! propose une réponse. Il peut aussi placer chaque courbe à la main.

use super::directivity::distinct;
use super::response::{complex, Complex};
use super::set::Set;
use super::{Mic, MicAngles, Symmetry};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Une courbe telle que lue.
struct Curve {
    name: String,
    frequencies_hz: Vec<f32>,
    spectrum: Vec<Complex>,
    has_phase: bool,
    distance_m: Option<f64>,
    /// Les niveaux n'ont pas de référence absolue.
    relative: bool,
}

/// Des courbes lues, qui attendent qu'on dise où était le micro.
pub struct Batch {
    pub names: Vec<String>,
    pub columns: Vec<Column>,
    pub distance_m: Option<f64>,
    pub relative: bool,
    /// Fichiers laissés de côté, et pourquoi.
    pub errors: Vec<FileError>,
    frequencies_hz: Vec<f32>,
    spectrum: Vec<Complex>,
    has_phase: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct FileError {
    pub file: String,
    pub reason: String,
}

/// Un nombre qui revient à la même place dans tous les noms.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    /// Les lettres qui le précèdent.
    pub label: String,
    /// Une valeur par courbe.
    #[serde(skip)]
    pub values: Vec<f64>,
    pub min: f64,
    pub max: f64,
}

/// D'où vient un angle.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Angle {
    Column { index: usize },
    Fixed { deg: f64 },
}

/// Ce que veulent dire les deux angles d'un nom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AngleSystem {
    /// De combien à gauche, de combien en haut.
    HorizontalVertical,
    /// Angle hors axe, puis de quel côté : 0 à gauche, 90 en haut.
    OffAxisRotation,
}

/// Où était le micro pour chaque courbe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Placement {
    /// Lu dans les noms.
    Names { system: AngleSystem, angles: [Angle; 2], distance_m: f64 },
    /// Donné courbe par courbe.
    List { mics: Vec<MicAngles> },
}

/// Ce que donne un placement, pour le vérifier avant d'importer.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Arrangement {
    pub positions: usize,
    /// Les deux angles, dans le système du placement.
    pub axes: [Axis; 2],
    /// Courbes à la même place qu'une autre, hors de l'axe.
    pub duplicates: usize,
    /// Celle que suggèrent les côtés mesurés.
    pub symmetry: Symmetry,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Axis {
    pub count: usize,
    pub min: f64,
    pub max: f64,
    /// `None` si le pas n'est pas régulier.
    pub step: Option<f64>,
}

impl Axis {
    fn new(values: &[f64]) -> Self {
        let step = values.get(1).map(|v| v - values[0]);
        let regular = step.filter(|s| values.windows(2).all(|w| (w[1] - w[0] - s).abs() < 0.05));
        Self { count: values.len(), min: values[0], max: values[values.len() - 1], step: regular }
    }
}

/// Lit tous les fichiers, sur tous les cœurs. Un fichier illisible n'empêche pas
/// de prendre les autres.
pub fn read_batch(
    files: &[String],
    load: impl Fn(usize) -> Result<Vec<u8>, String> + Sync,
) -> Result<Batch, String> {
    let workers = std::thread::available_parallelism().map_or(4, usize::from);
    let per_worker = files.len().div_ceil(workers).max(1);
    let load = &load;
    let parsed: Vec<Result<Vec<Curve>, String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = files
            .chunks(per_worker)
            .enumerate()
            .map(|(w, part)| {
                scope.spawn(move || {
                    let one = |(i, name): (usize, &String)| read(name, &load(w * per_worker + i)?);
                    part.iter().enumerate().map(one).collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().expect("lecture d'un fichier")).collect()
    });

    let mut batch = Batch {
        names: vec![],
        columns: vec![],
        distance_m: None,
        relative: false,
        errors: vec![],
        frequencies_hz: vec![],
        spectrum: vec![],
        has_phase: true,
    };
    for (file, result) in files.iter().zip(parsed) {
        let added = result.and_then(|curves| {
            if batch.names.is_empty() {
                batch.frequencies_hz = curves[0].frequencies_hz.clone();
            }
            if curves.iter().any(|c| c.frequencies_hz != batch.frequencies_hz) {
                return Err("pas les mêmes fréquences que les autres fichiers".into());
            }
            Ok(curves)
        });
        match added {
            Ok(curves) => {
                for c in curves {
                    batch.names.push(c.name);
                    batch.spectrum.extend(c.spectrum);
                    batch.has_phase &= c.has_phase;
                    batch.relative |= c.relative;
                    batch.distance_m = batch.distance_m.or(c.distance_m);
                }
            }
            Err(reason) => batch.errors.push(FileError { file: file.clone(), reason }),
        }
    }
    if batch.names.is_empty() {
        let first = batch.errors.first().map_or("aucun fichier".into(), |e| format!("{} : {}", e.file, e.reason));
        return Err(first);
    }
    batch.columns = columns_in(&batch.names);
    Ok(batch)
}

impl Batch {
    pub fn band_hz(&self) -> [f64; 2] {
        [self.frequencies_hz[0].into(), self.frequencies_hz[self.frequencies_hz.len() - 1].into()]
    }

    pub fn has_phase(&self) -> bool {
        self.has_phase
    }

    /// Un placement plausible, d'après les noms puis l'étendue des nombres.
    pub fn guess(&self) -> Placement {
        let labelled = |names: &[&str]| self.columns.iter().position(|c| names.contains(&c.label.as_str()));
        let mut varying: Vec<usize> = (0..self.columns.len()).filter(|i| {
            let c = &self.columns[*i];
            c.min < c.max && c.min >= -360.0 && c.max <= 360.0
        }).collect();
        varying.sort_by(|a, b| self.columns[*b].max.total_cmp(&self.columns[*a].max));
        let roll = labelled(&["roulis", "roll", "rot", "rotation", "phi", "r"]);
        let off_axis = labelled(&["plateau", "theta", "p", "t"]);
        let horizontal = labelled(&["h", "hor", "horiz", "horizontal", "az", "azimut", "azimuth"]);
        let vertical = labelled(&["v", "ver", "vert", "vertical", "el", "elevation"]);
        let other = |known: Option<usize>| varying.iter().copied().find(|i| Some(*i) != known);
        let (system, found) = if horizontal.is_some() || vertical.is_some() {
            let first = horizontal.or_else(|| other(vertical));
            (AngleSystem::HorizontalVertical, [first, vertical.or_else(|| other(first))])
        } else {
            let first = off_axis.or_else(|| other(roll));
            let second = roll.or_else(|| other(first));
            // Un seul angle : c'est une coupe, horizontale faute de mieux.
            let system = if second.is_some() { AngleSystem::OffAxisRotation } else { AngleSystem::HorizontalVertical };
            (system, [first, second])
        };
        let angles = found.map(|c| c.map_or(Angle::Fixed { deg: 0.0 }, |index| Angle::Column { index }));
        Placement::Names { system, angles, distance_m: self.distance_m.unwrap_or(1.0) }
    }

    /// La place que dit chaque nom, lu avec ceux qui s'écrivent pareil : un fichier
    /// nommé autrement n'empêche pas de lire les autres. `None` : aucun angle.
    pub fn suggested(&self) -> Vec<Option<MicAngles>> {
        let mut alike: HashMap<Vec<String>, Vec<usize>> = HashMap::new();
        for (i, name) in self.names.iter().enumerate() {
            alike.entry(numbers_in(name).into_iter().map(|(label, _)| label).collect()).or_default().push(i);
        }
        let mut out = vec![None; self.names.len()];
        for ranks in alike.into_values() {
            let names: Vec<String> = ranks.iter().map(|i| self.names[*i].clone()).collect();
            let part = Batch {
                columns: columns_in(&names),
                names,
                distance_m: self.distance_m,
                relative: self.relative,
                errors: vec![],
                frequencies_hz: vec![],
                spectrum: vec![],
                has_phase: self.has_phase,
            };
            let guess = part.guess();
            let read = matches!(&guess, Placement::Names { angles, .. } if angles.iter().any(|a| matches!(a, Angle::Column { .. })));
            if let (true, Ok(mics)) = (read, part.mics(&guess)) {
                ranks.iter().zip(mics).for_each(|(i, m)| out[*i] = Some(m.angles()));
            }
        }
        out
    }

    /// Les deux angles de chaque courbe, tels que donnés.
    fn given(&self, placement: &Placement) -> Result<Vec<[f64; 2]>, String> {
        match placement {
            Placement::List { mics } if mics.len() != self.names.len() => Err("il faut une position par courbe".into()),
            Placement::List { mics } => Ok(mics.iter().map(|m| [m.horizontal_deg, m.vertical_deg]).collect()),
            Placement::Names { angles, .. } => {
                let at = |angle: Angle, i: usize| match angle {
                    Angle::Fixed { deg } => Ok(deg),
                    Angle::Column { index } => {
                        self.columns.get(index).map(|c| c.values[i]).ok_or("colonne d'angle inconnue")
                    }
                };
                (0..self.names.len()).map(|i| Ok([at(angles[0], i)?, at(angles[1], i)?])).collect()
            }
        }
    }

    pub fn mics(&self, placement: &Placement) -> Result<Vec<Mic>, String> {
        let place = |(i, [a, b]): (usize, [f64; 2])| {
            let mic = match placement {
                Placement::Names { system: AngleSystem::OffAxisRotation, distance_m, .. } => Mic::new(a, b, *distance_m),
                Placement::Names { distance_m, .. } => {
                    Mic::from_angles(&MicAngles { horizontal_deg: a, vertical_deg: b, distance_m: *distance_m })
                }
                Placement::List { mics } => Mic::from_angles(&mics[i]),
            };
            if !(a.abs() <= 360.0 && b.abs() <= 360.0 && mic.check()) {
                return Err(format!("« {} » : angle ou distance hors domaine", self.names[i]));
            }
            Ok(mic)
        };
        self.given(placement)?.into_iter().enumerate().map(place).collect()
    }

    pub fn arrange(&self, placement: &Placement) -> Result<Arrangement, String> {
        let mics = self.mics(placement)?;
        let given = self.given(placement)?;
        let key = |m: &Mic| ((m.plateau_deg * 20.0).round() as i64, (m.roll_deg * 20.0).round() as i64);
        let off_axis: Vec<&Mic> = mics.iter().filter(|m| m.plateau_deg > 0.05 && m.plateau_deg < 179.95).collect();
        let unique: HashSet<_> = off_axis.iter().map(|m| key(m)).collect();
        let sides = distinct(off_axis.iter().map(|m| m.roll_deg)).len();
        // Un côté jamais mesuré se déduit sans doute de l'autre.
        let measured = |side: fn(DVec3) -> f64| off_axis.iter().any(|m| side(m.direction()) < -1e-3);
        let symmetry = match (measured(|d| d.y), measured(|d| d.z)) {
            (false, false) if sides > 1 => Symmetry::Quarter,
            (true, false) if sides > 2 => Symmetry::TopBottom,
            (false, true) if sides > 2 => Symmetry::LeftRight,
            _ => Symmetry::None,
        };
        Ok(Arrangement {
            positions: mics.len(),
            axes: [0, 1].map(|k| Axis::new(&distinct(given.iter().map(|g| g[k])))),
            duplicates: off_axis.len() - unique.len(),
            symmetry,
        })
    }

    pub fn into_set(mut self, placement: &Placement) -> Result<Set, String> {
        self.lend_set(placement, |set| Ok(std::mem::replace(set, Set { frequencies_hz: vec![], mics: vec![], has_phase: false, spectrum: vec![] })))
    }

    /// Le relevé, le temps de l'écrire. Les mesures reviennent ensuite dans le lot : si
    /// l'écriture échoue, rien n'est à relire. Elles pèsent trop lourd pour être copiées.
    pub fn lend_set<T>(&mut self, placement: &Placement, write: impl FnOnce(&mut Set) -> Result<T, String>) -> Result<T, String> {
        let mics = self.mics(placement)?;
        let mut set = Set {
            frequencies_hz: std::mem::take(&mut self.frequencies_hz),
            mics,
            has_phase: self.has_phase,
            spectrum: std::mem::take(&mut self.spectrum),
        };
        let out = set.check().and_then(|()| write(&mut set));
        (self.frequencies_hz, self.spectrum) = (set.frequencies_hz, set.spectrum);
        out
    }
}

fn read(file_name: &str, bytes: &[u8]) -> Result<Vec<Curve>, String> {
    // Les vieux logiciels n'écrivent pas en UTF-8 ; seuls les nombres comptent.
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}');
    let stem = file_name.rsplit_once('.').map_or(file_name, |(s, _)| s);
    let curves = if text.starts_with("SourceDesc=VACS_Data_Text") { vacs(stem, text)? } else { vec![columns(stem, text)?] };
    for c in &curves {
        let hz = &c.frequencies_hz;
        if hz.len() < 2 || hz[0] <= 0.0 || !hz.windows(2).all(|w| w[0] < w[1]) {
            return Err("il faut des fréquences positives et croissantes".into());
        }
        if !c.spectrum.iter().flatten().all(|v| v.is_finite()) {
            return Err("valeurs illisibles".into());
        }
    }
    Ok(curves)
}

/// Les nombres en tête de ligne. Séparés par espaces, tabulations, « ; » ou « , »,
/// avec point ou virgule décimale.
fn numbers(line: &str) -> Vec<f64> {
    let line = line.trim();
    let words: Vec<&str> = line.split_whitespace().collect();
    let decimal_comma = line.contains(';')
        || words.len() > 1 && words.iter().all(|w| !w.ends_with(',') && w.matches(',').count() <= 1);
    let split = |c: char| c.is_whitespace() || c == ';' || (c == ',' && !decimal_comma);
    line.split(split)
        .filter(|w| !w.is_empty())
        .map_while(|w| w.replace(',', ".").parse().ok())
        .collect()
}

fn columns(stem: &str, text: &str) -> Result<Curve, String> {
    let mut rows: Vec<[f64; 3]> = Vec::new();
    let mut has_phase = true;
    for line in text.lines() {
        // Les en-têtes et commentaires ne commencent pas par deux nombres.
        match numbers(line)[..] {
            [f, db, phase, ..] if f > 0.0 => rows.push([f, db, phase]),
            [f, db] if f > 0.0 => {
                has_phase = false;
                rows.push([f, db, 0.0]);
            }
            _ => {}
        }
    }
    if rows.len() < 8 {
        return Err("pas une réponse en fréquence : il faut des lignes « fréquence, niveau dB, phase »".into());
    }
    Ok(Curve {
        name: stem.into(),
        frequencies_hz: rows.iter().map(|r| r[0] as f32).collect(),
        spectrum: rows.iter().map(|r| complex(r[1], if has_phase { r[2] } else { 0.0 })).collect(),
        has_phase,
        distance_m: None,
        relative: false,
    })
}

/// Les nombres d'un nom, chacun avec le mot qui le précède. Un tiret juste avant
/// un nombre est un signe, sauf entre deux nombres.
fn numbers_in(name: &str) -> Vec<(String, f64)> {
    let chars: Vec<char> = name.to_lowercase().chars().collect();
    let (mut out, mut word, mut i) = (Vec::new(), String::new(), 0);
    let digit = |i: usize| chars.get(i).is_some_and(char::is_ascii_digit);
    while i < chars.len() {
        let c = chars[i];
        let signed = matches!(c, '-' | '+') && digit(i + 1) && !(i > 0 && digit(i - 1));
        if signed || digit(i) {
            let start = i;
            i += 1;
            while digit(i) || (chars.get(i) == Some(&'.') && digit(i + 1)) {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            if let Ok(v) = text.parse() {
                out.push((std::mem::take(&mut word), v));
            }
            continue;
        }
        if c.is_alphabetic() {
            // Un mot ne garde que sa fin : « mesure hor 10 » se lit « hor ».
            if i > 0 && !chars[i - 1].is_alphabetic() {
                word.clear();
            }
            word.push(c);
        }
        i += 1;
    }
    out
}

fn columns_in(names: &[String]) -> Vec<Column> {
    let read: Vec<_> = names.iter().map(|n| numbers_in(n)).collect();
    let count = read[0].len();
    if read.iter().any(|r| r.len() != count) {
        return Vec::new();
    }
    (0..count)
        .map(|c| {
            let values: Vec<f64> = read.iter().map(|r| r[c].1).collect();
            Column {
                label: read[0][c].0.clone(),
                min: values.iter().copied().fold(f64::INFINITY, f64::min),
                max: values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                values,
            }
        })
        .collect()
}

fn vacs(stem: &str, text: &str) -> Result<Vec<Curve>, String> {
    let field = |key: &str| {
        let value = text.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('='))?;
        Some(value.trim().trim_matches('\''))
    };
    let list = |key: &str| -> Vec<f64> {
        field(key).map_or(Vec::new(), |v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect())
    };
    // Parties réelle et imaginaire, ou amplitude et phase.
    let cartesian = field("Data_Format") == Some("Complex");
    if !(cartesian || field("Data_Format") == Some("Ampl_Phase")) || field("Data_Domain") != Some("Frequency") {
        return Err("export VACS : choisis « Ampl_Phase » ou « Complex » en fréquence".into());
    }
    if field("Data_AbscUnit") != Some("Hz") || !(cartesian || field("Data_Phase_AngularFormat") == Some("degree")) {
        return Err("export VACS : il faut des Hz et une phase en degrés".into());
    }
    let block = |start: &str, end: &str| -> Vec<Vec<f64>> {
        let lines = text.lines().skip_while(|l| l.trim() != start).skip(1).take_while(|l| l.trim() != end);
        lines.map(numbers).filter(|r| !r.is_empty()).collect()
    };
    let mut rows = block(field("StartString_Data").unwrap_or("Data"), field("EndString_Data").unwrap_or("Data_End"));
    // Un contour range ses fréquences à part, une par ligne de données.
    if let Some(start) = field("StartString_Absc") {
        let hz = block(start, field("EndString_Absc").unwrap_or("Abscissa_End")).concat();
        if hz.len() != rows.len() {
            return Err("export VACS : autant de fréquences que de lignes attendues".into());
        }
        rows.iter_mut().zip(hz).for_each(|(row, f)| row.insert(0, f));
    }
    if cartesian {
        for z in rows.iter_mut().flat_map(|r| r.get_mut(1..).unwrap_or_default().chunks_exact_mut(2)) {
            (z[0], z[1]) = (z[0].hypot(z[1]), z[1].atan2(z[0]).to_degrees());
        }
    }
    let width = rows.first().map_or(0, Vec::len);
    if width < 3 || width % 2 == 0 || rows.iter().any(|r| r.len() != width) {
        return Err("export VACS : tableau incomplet".into());
    }
    let count = (width - 1) / 2;
    let angles = list("Param_Coord_x2");
    let spherical = field("Param_Coord_Type") == Some("Spherical") && angles.len() == count;
    let legend = field("Data_Legend").unwrap_or("VACS");
    let distance_m = spherical.then(|| list("Param_Coord_x1").first().copied()).flatten();
    // « Curve at: 10.35 deg »
    let single = legend.strip_prefix("Curve at:").and_then(|v| v.trim().strip_suffix("deg")?.trim().parse().ok());
    let relative = field("Data_BaseUnit") != Some("Pa");
    Ok((0..count)
        .map(|i| {
            let angle_deg: Option<f64> = if spherical { Some(angles[i]) } else { single };
            // Pascals en dB SPL ; la valeur crête vaut √2 fois l'efficace.
            let peak = if field("Data_LevelType") == Some("Peak") { 2f64.sqrt() } else { 1.0 };
            let reference = if relative { 1.0 } else { 2e-5 * peak };
            Curve {
                name: angle_deg.map_or(stem.to_string(), |a| format!("{stem} angle {a}")),
                frequencies_hz: rows.iter().map(|r| r[0] as f32).collect(),
                spectrum: rows
                    .iter()
                    .map(|r| complex(20.0 * (r[1 + 2 * i] / reference).max(1e-10).log10(), r[2 + 2 * i]))
                    .collect(),
                has_phase: true,
                distance_m,
                relative,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(line: &str) -> String {
        let rows: String = (1..=10).map(|i| line.replace('F', &(i * 100).to_string()) + "\n").collect();
        format!("* Mesure du 12/03\n\"Freq\" \"SPL\"\n{rows}")
    }

    fn batch(files: &[(&str, String)]) -> Result<Batch, String> {
        let names: Vec<String> = files.iter().map(|f| f.0.to_string()).collect();
        read_batch(&names, |i| Ok(files[i].1.clone().into_bytes()))
    }

    #[test]
    fn every_usual_column_layout_reads_the_same() {
        for line in ["F 90.5 -12.5", "F\t90,5\t-12,5", "F;90,5;-12,5", "F, 90.5, -12.5", "F,90.5,-12.5"] {
            let c = &read("a.frd", text(line).as_bytes()).unwrap()[0];
            assert_eq!(c.frequencies_hz[..2], [100.0, 200.0], "{line}");
            assert_eq!(c.spectrum[0], complex(90.5, -12.5), "{line}");
            assert!(c.has_phase, "{line}");
        }
        assert!(!read("a.txt", text("F 90").as_bytes()).unwrap()[0].has_phase);
    }

    #[test]
    fn what_is_not_a_response_is_refused() {
        assert!(read("a.txt", b"bonjour\n12 lignes\n").is_err());
        assert!(read("a.txt", text("100 90").as_bytes()).is_err(), "fréquence qui n'avance pas");
        // Un mauvais fichier est signalé, les autres passent.
        let b = batch(&[("a 1.txt", text("F 90 0")), ("a 2.txt", "rien".into()), ("a 3.txt", text("F1 90 0"))]).unwrap();
        assert_eq!((b.names.len(), b.errors.len()), (1, 2));
    }

    #[test]
    fn numbers_are_read_in_names() {
        let read = |n: &str| numbers_in(n).into_iter().map(|(l, v)| format!("{l}={v}")).collect::<Vec<_>>().join(" ");
        assert_eq!(read("SA303 grave_P010_R045"), "sa=303 p=10 r=45");
        assert_eq!(read("mesure hor -22.5"), "hor=-22.5");
        assert_eq!(read("120-30"), "=120 =30");
    }

    #[test]
    fn a_bench_run_is_recognised() {
        let grid = |label: &dyn Fn(i32, i32) -> String, rolls: &[i32]| {
            let files: Vec<_> = (0..=18)
                .flat_map(|p| rolls.iter().map(move |r| (p * 10, *r)))
                .map(|(p, r)| (label(p, r), text("F 90 0")))
                .collect();
            let files: Vec<_> = files.iter().map(|(n, t)| (n.as_str(), t.clone())).collect();
            let b = batch(&files).unwrap();
            b.arrange(&b.guess()).unwrap()
        };
        let quarter = [0, 30, 60, 90];
        for label in [
            &(|p, r| format!("SA303_roulis{r}_plateau{p}.frd")) as &dyn Fn(i32, i32) -> String,
            &|p, r| format!("{p}_{r}.txt"),
        ] {
            let a = grid(label, &quarter);
            assert_eq!((a.axes[0].count, a.axes[0].step, a.axes[1].count, a.axes[1].max), (19, Some(10.0), 4, 90.0));
            assert_eq!((a.duplicates, a.symmetry), (0, Symmetry::Quarter));
        }
        let named = |p: i32, r: i32| format!("P{p}R{r}.frd");
        assert_eq!(grid(&named, &[0, 60, 120, 180]).symmetry, Symmetry::TopBottom);
        assert_eq!(grid(&named, &[270, 0, 90]).symmetry, Symmetry::LeftRight);
        assert_eq!(grid(&named, &[0, 90, 180, 270]).symmetry, Symmetry::None);
        // Une coupe verticale, de −90 à 90.
        let files: Vec<_> = (-9..=9).map(|a| (format!("V{}.txt", a * 10), text("F 90"))).collect();
        let files: Vec<_> = files.iter().map(|(n, t)| (n.as_str(), t.clone())).collect();
        let b = batch(&files).unwrap();
        let angles = [Angle::Fixed { deg: 0.0 }, Angle::Column { index: 0 }];
        assert_eq!(b.guess(), Placement::Names { system: AngleSystem::HorizontalVertical, angles, distance_m: 1.0 });
        let mics = b.mics(&b.guess()).unwrap();
        assert_eq!((mics[0], mics[18]), (Mic::new(90.0, 270.0, 1.0), Mic::new(90.0, 90.0, 1.0)));
    }

    #[test]
    fn each_name_suggests_its_own_place() {
        let names = ["CCA axe.txt", "CCA H+30 V+0.txt", "CCA H-45 V+10.txt", "dos H180.txt"];
        let b = batch(&names.map(|n| (n, text("F 90")))).unwrap();
        let found: Vec<_> = b.suggested().iter().map(|m| m.map(|m| [m.horizontal_deg.round().abs() * m.horizontal_deg.signum(), m.vertical_deg.round()])).collect();
        assert_eq!(found[..3], [None, Some([30.0, 0.0]), Some([-45.0, 10.0])]);
        assert_eq!(found[3].unwrap()[0].abs(), 180.0);
    }

    #[test]
    fn curves_can_be_placed_by_hand() {
        let b = batch(&[("face.txt", text("F 90")), ("cote.txt", text("F 80"))]).unwrap();
        let at = |horizontal_deg, vertical_deg| MicAngles { horizontal_deg, vertical_deg, distance_m: 3.0 };
        assert!(b.mics(&Placement::List { mics: vec![at(0.0, 0.0)] }).is_err());
        let mics = b.mics(&Placement::List { mics: vec![at(0.0, 0.0), at(-90.0, 0.0)] }).unwrap();
        assert_eq!(mics, [Mic::new(0.0, 0.0, 3.0), Mic::new(90.0, 180.0, 3.0)]);
        assert!(b.mics(&Placement::List { mics: vec![at(0.0, 0.0), at(f64::NAN, 0.0)] }).is_err());
    }

    #[test]
    fn vacs_gives_one_curve_per_angle() {
        let file = "SourceDesc=VACS_Data_Text\r\nStartString_Data=Data\r\nEndString_Data=Data_End\r\n\
            Data_Format=Ampl_Phase\r\nData_Domain=Frequency\r\nData_Phase_AngularFormat=degree\r\n\
            Data_AbscUnit=Hz\r\nData_BaseUnit=''\r\nData_Legend='x'\r\nParam_Coord_x1=2\r\n\
            Param_Coord_x2='-10,0'\r\nParam_Coord_Type=Spherical\r\nData\r\n\
            100 0.5 20 1 0\r\n200 0.1 30 1 0\r\nData_End\r\n";
        let b = batch(&[("iso.txt", file.into())]).unwrap();
        assert!(b.relative && b.has_phase());
        assert_eq!(b.guess(), Placement::Names {
            system: AngleSystem::HorizontalVertical,
            angles: [Angle::Column { index: 0 }, Angle::Fixed { deg: 0.0 }],
            distance_m: 2.0,
        });
        assert_eq!(b.spectrum[1], complex(-20.0, 30.0));
        let guess = b.guess();
        let set = b.into_set(&guess).unwrap();
        assert_eq!(set.mics[0], Mic::new(10.0, 180.0, 2.0));
        assert!(read("iso.txt", file.replace("Ampl_Phase", "Real_Imag").as_bytes()).is_err());
    }

    #[test]
    fn a_vacs_contour_keeps_its_frequencies_apart() {
        let file = "SourceDesc=VACS_Data_Text\r\nStartString_Absc=Abscissa\r\nEndString_Absc=Abscissa_End\r\n\
            StartString_Data=Data\r\nEndString_Data=Data_End\r\nData_Format=Complex\r\nData_Domain=Frequency\r\n\
            Data_AbscUnit=Hz\r\nData_BaseUnit=''\r\nParam_Coord_x1=1\r\nParam_Coord_x2='-10,0'\r\n\
            Param_Coord_Type=Spherical\r\nAbscissa\r\n 100\r\n 200\r\nAbscissa_End\r\n \r\nData\r\n\
            0 0.5 1 0\r\n-0.1 0 1 0\r\nData_End\r\n";
        let b = batch(&[("h.txt", file.into())]).unwrap();
        assert_eq!(b.frequencies_hz, [100.0, 200.0]);
        assert_eq!(b.spectrum[..2], [complex(20.0 * 0.5f64.log10(), 90.0), complex(-20.0, 180.0)]);
        assert!(read("h.txt", file.replace(" 200\r\n", "").as_bytes()).is_err());
    }
}
