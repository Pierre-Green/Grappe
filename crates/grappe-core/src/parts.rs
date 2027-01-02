//! Le fichier de pièces, `.grain` : une ou plusieurs pièces de la bibliothèque, entières,
//! son et accroche ensemble. `docs/format-pieces.md` le décrit.
//!
//! ```text
//! parts.json            les fiches, et les dossiers des enceintes
//! files/<empreinte>     relevés complets, ballons et modèles 3D d'origine
//! ```
//!
//! Un projet emporte des relevés réduits et des modèles allégés, assez pour calculer.
//! Ici tout est complet : celui qui reçoit la pièce peut continuer à travailler dessus.

use grappe_rigging::bumper::{BumperBarModel, BumperModel};
use crate::equipment::{fingerprint, folder_differences, is_fingerprint, Equipment, Folder, Part};
use grain_format::Grain;
use grappe_acoustics::Directivity;
use grappe_loudspeaker::check_id;
use grappe_loudspeaker::set::Reader;
use crate::project::{entry, MAX_FILE_BYTES, MAX_PROJECT_BYTES};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Seek, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const EXTENSION: &str = "grain";
const FORMAT: &str = "grain";
const VERSION: u32 = 1;
const SHEETS: &str = "parts.json";
/// Ce que l'application sait afficher.
const MESHES: [&str; 3] = ["stl", "3mf", "glb"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Family {
    Speakers,
    Cabinets,
    Bumpers,
    BumperBars,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    pub kind: Family,
    pub id: String,
}

fn ids(parts: &Equipment) -> Vec<(Key, &str)> {
    fn of<T: Part>(kind: Family, parts: &[T]) -> impl Iterator<Item = (Key, &str)> {
        parts.iter().map(move |p| (Key { kind, id: p.id().into() }, p.name()))
    }
    of(Family::Speakers, &parts.speakers)
        .chain(of(Family::Cabinets, &parts.cabinets))
        .chain(of(Family::Bumpers, &parts.bumpers))
        .chain(of(Family::BumperBars, &parts.bumper_bars))
        .collect()
}

/// Les fichiers que ces pièces désignent. Le modèle 3D est celui d'origine.
fn files(parts: &Equipment) -> BTreeSet<&str> {
    parts.folders.iter().flat_map(|f| f.sets.values().chain(f.mesh.iter().map(|m| &m.source)).chain(&f.balloons)).map(String::as_str).collect()
}

/// Prend ces pièces dans la bibliothèque. Un bumper vient toujours avec sa barre.
pub fn gather(
    library: &Equipment,
    wanted: &[Key],
    folder: impl Fn(&str) -> Result<Option<Folder>, String>,
) -> Result<Equipment, String> {
    fn take<T: Part>(into: &mut Vec<T>, from: &[T], id: &str) -> Result<(), String> {
        if into.iter().all(|p| p.id() != id) {
            into.push(from.iter().find(|p| p.id() == id).ok_or("cette pièce n'est plus dans la bibliothèque")?.clone());
        }
        Ok(())
    }
    let mut out = Equipment::default();
    for Key { kind, id } in wanted {
        match kind {
            Family::Speakers => take(&mut out.speakers, &library.speakers, id)?,
            Family::Cabinets => take(&mut out.cabinets, &library.cabinets, id)?,
            Family::BumperBars => take(&mut out.bumper_bars, &library.bumper_bars, id)?,
            Family::Bumpers => {
                take(&mut out.bumpers, &library.bumpers, id)?;
                let bar = library.bumpers.iter().find(|b| &b.id == id).and_then(|b| b.bar(&library.bumper_bars));
                if let Some(bar) = bar {
                    take(&mut out.bumper_bars, &library.bumper_bars, &bar.id)?;
                }
            }
        }
        if matches!(kind, Family::Speakers | Family::Cabinets) && out.folder(id).is_none() {
            out.folders.extend(folder(id)?);
        }
    }
    Ok(out)
}

#[derive(Serialize)]
struct Written<'a> {
    format: &'static str,
    version: u32,
    parts: &'a Equipment,
}

#[derive(Deserialize)]
struct Head {
    format: String,
    version: u32,
}

#[derive(Deserialize)]
struct Content {
    parts: Equipment,
}

/// Contrairement à un projet, un fichier qui manque arrête tout : la pièce arriverait
/// incomplète sans que personne le sache.
pub fn write(
    target: impl Write + Seek,
    parts: &Equipment,
    mut open: impl FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    let failed = |e: zip::result::ZipError| format!("écriture : {e}");
    let packed = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut archive = ZipWriter::new(target);
    archive.start_file(SHEETS, packed).map_err(failed)?;
    let written = Written { format: FORMAT, version: VERSION, parts };
    serde_json::to_writer_pretty(&mut archive, &written).map_err(|e| e.to_string())?;
    for hash in files(parts) {
        archive.start_file(format!("files/{hash}"), packed).map_err(failed)?;
        archive.write_all(&open(hash)?).map_err(|e| format!("écriture : {e}"))?;
    }
    archive.finish().map_err(failed)?.flush().map_err(|e| format!("écriture : {e}"))
}

/// Lit et vérifie tout le fichier. `keep` reçoit chaque fichier lourd, son contenu
/// contrôlé.
pub fn read(source: impl Read + Seek, mut keep: impl FnMut(&str, &[u8]) -> Result<(), String>) -> Result<Equipment, String> {
    const OTHER: &str = "ce fichier ne contient pas de pièces";
    let mut archive = ZipArchive::new(source).map_err(|_| OTHER)?;
    if archive.index_for_name(SHEETS).is_none() {
        return Err(OTHER.into());
    }
    let raw = entry(&mut archive, SHEETS, MAX_PROJECT_BYTES)?;
    let head: Head = serde_json::from_slice(&raw).map_err(|_| OTHER)?;
    if head.format != FORMAT {
        return Err(OTHER.into());
    }
    if head.version > VERSION {
        return Err("ce fichier vient d'une version plus récente du logiciel : mets-le à jour pour l'ouvrir".into());
    }
    let Content { parts } = serde_json::from_slice(&raw).map_err(|e| format!("fichier abîmé : {e}"))?;
    check(&parts)?;
    let sets: BTreeSet<&str> = parts.folders.iter().flat_map(|f| f.sets.values()).map(String::as_str).collect();
    for hash in files(&parts) {
        let path = format!("files/{hash}");
        let bytes = entry(&mut archive, &path, MAX_FILE_BYTES)?;
        if fingerprint(&bytes) != hash {
            return Err(format!("fichier abîmé : le contenu de {path} a changé"));
        }
        if sets.contains(hash) {
            Reader::open(Cursor::new(&bytes)).map_err(|e| format!("relevé illisible : {e}"))?;
        }
        for b in parts.folders.iter().filter(|f| f.balloons.as_ref().is_some_and(|b| b == hash)).filter_map(|f| f.data.balloons.as_ref()) {
            let loaded = Grain::open(Cursor::new(&bytes)).and_then(|mut g| Directivity::load(&mut g, b.variant.as_deref()));
            loaded.map_err(|e| format!("ballons illisibles : {e}"))?;
        }
        keep(hash, &bytes)?;
    }
    Ok(parts)
}

fn check(parts: &Equipment) -> Result<(), String> {
    parts.check()?;
    let named = |name: &str, r: Result<(), String>| r.map_err(|e| format!("« {name} » : {e}"));
    parts.speakers.iter().try_for_each(|p| named(&p.name, p.check()))?;
    parts.bumpers.iter().try_for_each(|p| named(&p.name, p.check()))?;
    parts.bumper_bars.iter().try_for_each(|p| named(&p.name, p.check()))?;
    if ids(parts).is_empty() {
        return Err("ce fichier ne contient aucune pièce".into());
    }
    // Une enceinte et un caisson partagent le même espace de dossiers.
    let mut owners = BTreeSet::new();
    for id in parts.speakers.iter().map(|s| &s.id).chain(parts.cabinets.iter().map(|c| &c.id)) {
        if !owners.insert(id) {
            return Err(format!("deux enceintes portent l'identifiant « {id} »"));
        }
    }
    let mut seen = BTreeSet::new();
    for f in &parts.folders {
        let id = &f.data.speaker_id;
        if !owners.contains(id) || !seen.insert(id) {
            return Err(format!("un dossier de mesures est de trop : « {id} »"));
        }
        for m in &f.data.measurements {
            check_id(&m.id)?;
            f.sets.get(&m.id).filter(|h| is_fingerprint(h)).ok_or_else(|| format!("le relevé « {} » manque", m.name))?;
        }
        if f.sets.len() != f.data.measurements.len() || f.data.mesh.is_some() != f.mesh.is_some() || f.data.balloons.is_some() != f.balloons.is_some() {
            return Err(format!("le dossier de « {id} » est incohérent"));
        }
        if let Some(mesh) = &f.data.mesh {
            let extension = mesh.file.rsplit_once('.').map(|e| e.1.to_lowercase());
            if !extension.is_some_and(|e| MESHES.contains(&e.as_str())) {
                return Err("modèle 3D : fichier STL, 3MF ou GLB attendu".into());
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    /// La bibliothèque ne l'a pas.
    New,
    /// Elle l'a, à l'identique.
    Same,
    /// Elle en a une autre version.
    Different,
}

/// Une pièce reçue, face à la bibliothèque.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Incoming {
    #[serde(flatten)]
    pub key: Key,
    pub name: String,
    pub status: Status,
    /// Ce qui diffère : « fiche », « mesures », « ballons », « modèle 3D ».
    pub parts: Vec<&'static str>,
    /// Elle peut prendre la place de celle de la bibliothèque.
    pub replaceable: bool,
    /// Ses cotes sont encore celles de départ.
    pub to_confirm: bool,
}

/// La barre se nomme toujours dans le bumper : sans cela, une barre reçue pourrait
/// devenir celle d'un bumper qui était déjà là.
fn name_bars(bumpers: &mut [BumperModel], bars: &[BumperBarModel]) {
    for b in bumpers {
        b.bumper_bar_id = b.bar(bars).map(|bar| bar.id.clone()).or(b.bumper_bar_id.take());
    }
}

/// `original` : pièce fournie avec le logiciel, dont la fiche ne se remplace pas.
/// `folder` donne le dossier complet d'une enceinte de la bibliothèque.
pub fn compare(
    parts: &Equipment,
    library: &Equipment,
    original: impl Fn(&Key) -> bool,
    folder: impl Fn(&str) -> Result<Option<Folder>, String>,
) -> Result<Vec<Incoming>, String> {
    fn sheet<T: Part>(mine: &[T], theirs: &[T], id: &str) -> Option<bool> {
        let find = |parts: &[T]| parts.iter().find(|p| p.id() == id).cloned();
        find(mine).map(|m| Some(m) == find(theirs))
    }
    let (mut named, mut known) = (parts.bumpers.clone(), library.bumpers.clone());
    name_bars(&mut named, &parts.bumper_bars);
    name_bars(&mut known, &library.bumper_bars);
    // Ce que la barre disait de ses bumpers vient de passer chez eux, comme à l'import.
    let [bars, known_bars] = [&parts.bumper_bars, &library.bumper_bars].map(|all| {
        all.iter().map(|b| BumperBarModel { compatible_bumpers: vec![], ..b.clone() }).collect::<Vec<_>>()
    });
    let unconfirmed = |k: &Key| match k.kind {
        Family::Speakers => parts.speakers.iter().any(|p| p.id == k.id && p.to_confirm),
        Family::Bumpers => parts.bumpers.iter().any(|p| p.id == k.id && p.to_confirm),
        Family::BumperBars => parts.bumper_bars.iter().any(|p| p.id == k.id && p.to_confirm),
        Family::Cabinets => false,
    };
    let mut out = Vec::new();
    for (key, name) in ids(parts) {
        let id = &key.id;
        let has_folder = matches!(key.kind, Family::Speakers | Family::Cabinets);
        let known = match key.kind {
            Family::Speakers => sheet(&library.speakers, &parts.speakers, id),
            Family::Cabinets => sheet(&library.cabinets, &parts.cabinets, id),
            Family::Bumpers => sheet(&known, &named, id),
            Family::BumperBars => sheet(&known_bars, &bars, id),
        };
        // Une enceinte ne prend pas le dossier d'une enceinte d'un autre type.
        let taken = match key.kind {
            Family::Speakers => library.cabinets.iter().any(|c| &c.id == id),
            Family::Cabinets => library.speakers.iter().any(|s| &s.id == id),
            _ => false,
        };
        let same_sheet = known == Some(true);
        let mut differs = if (known.is_some() || taken) && !same_sheet { vec!["fiche"] } else { vec![] };
        if known.is_some() && has_folder {
            differs.extend(folder_differences(parts.folder(id), folder(id)?.as_ref()));
        }
        out.push(Incoming {
            status: match known {
                None if !taken => Status::New,
                _ if differs.is_empty() => Status::Same,
                _ => Status::Different,
            },
            parts: differs,
            // Les mesures d'une enceinte d'origine appartiennent à l'utilisateur. Un fichier
            // qui n'en a pas n'a rien à lui apporter.
            replaceable: !taken && (!original(&key) || (same_sheet && parts.folder(id).is_some())),
            name: name.into(),
            to_confirm: unconfirmed(&key),
            key,
        });
    }
    Ok(out)
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Action {
    /// La bibliothèque garde la sienne.
    Skip,
    /// Entrer telle quelle, à la place de l'ancienne s'il y en a une.
    Take,
    /// Entrer à côté de l'ancienne, sous cet identifiant.
    Copy { new_id: String },
}

#[derive(Clone, Debug, Deserialize)]
pub struct Choice {
    #[serde(flatten)]
    pub key: Key,
    #[serde(flatten)]
    pub action: Action,
}

/// Ce qui doit entrer dans la bibliothèque, une fois les choix appliqués. Une pièce
/// renommée l'est aussi dans celles qui la citent.
pub fn settle(mut parts: Equipment, choices: &[Choice]) -> Result<Equipment, String> {
    name_bars(&mut parts.bumpers, &parts.bumper_bars);
    let chosen: BTreeMap<Key, &Action> = choices.iter().map(|c| (c.key.clone(), &c.action)).collect();
    let mut renamed: BTreeMap<Key, String> = BTreeMap::new();
    let mut kept: BTreeSet<Key> = BTreeSet::new();
    for (key, name) in ids(&parts) {
        match chosen.get(&key) {
            None => return Err(format!("il manque un choix pour « {name} »")),
            Some(Action::Skip) => {}
            Some(Action::Take) => drop(kept.insert(key)),
            Some(Action::Copy { new_id }) => {
                check_id(new_id)?;
                kept.insert(key.clone());
                renamed.insert(key, new_id.clone());
            }
        }
    }
    let wanted = |kind: Family, id: &str| kept.contains(&Key { kind, id: id.into() });
    parts.speakers.retain(|p| wanted(Family::Speakers, &p.id));
    parts.cabinets.retain(|p| wanted(Family::Cabinets, &p.id));
    parts.bumpers.retain(|p| wanted(Family::Bumpers, &p.id));
    parts.bumper_bars.retain(|p| wanted(Family::BumperBars, &p.id));
    parts.folders.retain(|f| wanted(Family::Speakers, &f.data.speaker_id) || wanted(Family::Cabinets, &f.data.speaker_id));
    (parts.targets, parts.materials, parts.adapters) = (vec![], vec![], vec![]);

    let follow = |kind: Family, id: &mut String| {
        if let Some(new) = renamed.get(&Key { kind, id: id.clone() }) {
            id.clone_from(new);
        }
    };
    let rename = |kind: Family, id: &mut String, name: &mut String| {
        let before = id.clone();
        follow(kind, id);
        if *id != before {
            name.push_str(" (reçue)");
        }
    };
    for p in &mut parts.speakers {
        p.compatible_below.iter_mut().for_each(|c| follow(Family::Speakers, &mut c.speaker_model_id));
        rename(Family::Speakers, &mut p.id, &mut p.name);
    }
    for p in &mut parts.cabinets {
        rename(Family::Cabinets, &mut p.id, &mut p.name);
    }
    for f in &mut parts.folders {
        follow(Family::Speakers, &mut f.data.speaker_id);
        follow(Family::Cabinets, &mut f.data.speaker_id);
    }
    for p in &mut parts.bumpers {
        p.compatible_speakers.iter_mut().for_each(|c| follow(Family::Speakers, &mut c.speaker_model_id));
        p.bumper_bar_id.iter_mut().for_each(|id| follow(Family::BumperBars, id));
        rename(Family::Bumpers, &mut p.id, &mut p.name);
    }
    for p in &mut parts.bumper_bars {
        p.compatible_bumpers.clear();
        rename(Family::BumperBars, &mut p.id, &mut p.name);
    }
    Ok(parts)
}
