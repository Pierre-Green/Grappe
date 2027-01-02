//! Commande `parts` : les fichiers de pièces `.grain` (`docs/format-pieces.md`).
//!
//! ```text
//! parts pack <dossier> <fichier.grain>   réunit un dossier de fiches, comme `pieces/sa303`
//! parts describe <fichier.grain>…        ce que contient chacun, une ligne de JSON par fichier
//! ```
//!
//! `describe` est lancé par `scripts/online.mjs`, qui l'écrit dans les manifests.

use grappe_acoustics::gll::{Model, ModelKind};
use grappe_acoustics::sheet::{CabinetKind, WaveguideFront};
use grappe_core::equipment::{fingerprint, EmbeddedMesh, Equipment, Folder};
use grappe_core::parts;
use grappe_loudspeaker::set::Reader;
use grappe_loudspeaker::SpeakerData;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::Path;
use std::process::ExitCode;

/// Les mêmes champs que la commande `gll`, et les barres.
#[derive(Serialize)]
struct Content {
    models: Vec<Model>,
    bumpers: usize,
    bars: usize,
}

fn open(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{} : {e}", path.display()))
}

/// Les fiches d'une famille, dans l'ordre de leurs noms. Pas de dossier : aucune.
fn sheets<T: DeserializeOwned>(dir: &Path) -> Result<Vec<T>, String> {
    if !dir.exists() {
        return Ok(vec![]);
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        files.push(entry.map_err(|e| e.to_string())?.path());
    }
    files.retain(|p| p.extension().is_some_and(|e| e == "json"));
    files.sort();
    files.iter().map(|p| serde_json::from_slice(&open(p)?).map_err(|e| format!("{} : {e}", p.display()))).collect()
}

fn pack(from: &Path, to: &Path) -> Result<(), String> {
    let mut all = Equipment {
        speakers: sheets(&from.join("speakers"))?,
        cabinets: sheets(&from.join("cabinets"))?,
        bumpers: sheets(&from.join("bumpers"))?,
        bumper_bars: sheets(&from.join("bumper-bars"))?,
        ..Default::default()
    };
    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    let mut keep = |bytes: Vec<u8>| {
        let hash = fingerprint(&bytes);
        files.insert(hash.clone(), bytes);
        hash
    };
    let data = from.join("speaker-data");
    let mut folders = Vec::new();
    for subject in all.subjects() {
        let dir = data.join(subject.id());
        if !dir.exists() {
            continue;
        }
        let mut sheet: SpeakerData = serde_json::from_slice(&open(&dir.join("speaker.json"))?).map_err(|e| format!("{} : {e}", subject.name()))?;
        let set = |id: &str| dir.join("measurements").join(format!("{id}.set"));
        let mut sets = BTreeMap::new();
        for m in &sheet.measurements {
            sets.insert(m.id.clone(), keep(open(&set(&m.id))?));
        }
        let mesh = match &sheet.mesh {
            // Chez l'enceinte, ou commun à plusieurs.
            Some(m) => {
                let own = dir.join(&m.file);
                let path = if own.exists() { own } else { data.join("shared").join(&m.file) };
                Some(EmbeddedMesh { source: keep(open(&path)?), light: None })
            }
            None => None,
        };
        // Son ballon vient avec : sinon elle n'en aurait un qu'au lancement suivant.
        let balloons = if subject.wants_balloon(&sheet) {
            let (file, bytes) = subject.make_balloon(&sheet, |m| {
                let mut file = Reader::open(File::open(set(&m.id)).map_err(|e| e.to_string())?)?;
                file.for_balloon(m)
            })?;
            sheet.balloons = Some(file);
            Some(keep(bytes))
        } else {
            sheet.balloons.as_ref().map(|b| open(&dir.join(&b.file))).transpose()?.map(&mut keep)
        };
        folders.push(Folder { data: sheet, sets, mesh, balloons });
    }
    all.folders = folders;
    let out = File::create(to).map_err(|e| format!("{} : {e}", to.display()))?;
    parts::write(BufWriter::new(out), &all, |hash| files.get(hash).cloned().ok_or_else(|| "fichier inconnu".into()))?;
    // Relu comme chez celui qui le reçoit.
    parts::read(BufReader::new(File::open(to).map_err(|e| e.to_string())?), |_, _| Ok(())).map(|_| ())
}

/// Une ouverture. 0 : la fiche ne la donne pas.
fn opening(deg: f64) -> Option<[f64; 2]> {
    (deg > 0.0).then_some([deg, deg])
}

/// Ce que disent les fiches, sans rien mesurer. Rangé par type, comme les modèles d'un GLL.
fn models(all: &Equipment) -> Vec<Model> {
    let direct = |kind| if kind == CabinetKind::Subwoofer { ModelKind::Subwoofer } else { ModelKind::PointSource };
    let speakers = all.speakers.iter().map(|s| {
        let (a, m) = (&s.acoustics, &s.mechanical);
        let kind = match (a.direct, a.wg_front) {
            (Some(d), _) => direct(d.kind),
            (None, WaveguideFront::ConstantCurvature) => ModelKind::Cca,
            (None, WaveguideFront::Isophase) => ModelKind::LineSource,
        };
        // Un guide n'a que sa limite basse : le haut vient de son ballon.
        let balloon = all.folder(&s.id).and_then(|f| f.data.balloons.as_ref()).map(|b| b.band_hz);
        let low = if a.fs > 0.0 { a.fs } else { balloon.map_or(20.0, |b| b[0]) };
        let band_hz = a.direct.map_or([low, balloon.map_or(20_000.0, |b| b[1])], |d| d.band_hz);
        let sub = kind == ModelKind::Subwoofer;
        Model {
            name: s.name.clone(), kind, versions: 1,
            size_mm: Some([s.width, m.height, m.depth]), mass_kg: Some(m.mass_kg), band_hz: band_hz.map(f64::round),
            horizontal_deg: opening(a.directivity_horizontal).filter(|_| !sub),
            // D'une boîte de grappe, c'est la grappe qui la fait.
            vertical_deg: opening(a.directivity_vertical).filter(|_| kind == ModelKind::PointSource),
        }
    });
    let cabinets = all.cabinets.iter().map(|c| {
        let kind = direct(c.kind);
        let covers = |deg| opening(deg).filter(|_| kind != ModelKind::Subwoofer);
        Model {
            name: c.name.clone(), kind, versions: 1,
            size_mm: Some([c.width, c.height, c.depth]), mass_kg: Some(c.mass_kg), band_hz: c.band_hz,
            horizontal_deg: covers(c.coverage_horizontal_deg), vertical_deg: covers(c.coverage_vertical_deg),
        }
    });
    let mut out: Vec<Model> = speakers.chain(cabinets).collect();
    out.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.name.cmp(&b.name)));
    out
}

fn describe(path: &str) -> Result<(), String> {
    let all = parts::read(BufReader::new(File::open(path).map_err(|e| e.to_string())?), |_, _| Ok(()))?;
    let content = Content { models: models(&all), bumpers: all.bumpers.len(), bars: all.bumper_bars.len() };
    println!("{}", serde_json::to_string(&content).map_err(|e| e.to_string())?);
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        ["pack", from, to] => pack(from.as_ref(), to.as_ref()),
        ["describe", ref files @ ..] if !files.is_empty() => files.iter().try_for_each(|f| describe(f).map_err(|e| format!("{f} : {e}"))),
        _ => {
            eprintln!("usage : parts pack <dossier> <fichier.grain>\n        parts describe <fichier.grain>…");
            return ExitCode::from(2);
        }
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
