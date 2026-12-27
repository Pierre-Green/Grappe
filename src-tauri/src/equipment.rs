//! Le matériel des projets : le copier depuis la bibliothèque, et garder ses
//! fichiers.
//!
//! Les relevés réduits, les ballons, les modèles 3D allégés et les sons sont dans `project-files/`, nommés
//! par leur empreinte. Les brouillons et la bibliothèque de sons les y laissent ; un fichier projet les
//! emporte, et les y remet à l'ouverture. La bibliothèque n'est jamais modifiée.

use crate::persistence;
use crate::speaker_files;
use grappe_core::scene::Scene;
use grappe_core::equipment::{fingerprint, is_fingerprint, EmbeddedMesh, Equipment, Folder, Needs};
use grappe_core::view::Subject;
use grappe_loudspeaker::set::Reader;
use grappe_loudspeaker::{BalloonFile, SpeakerData};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

fn store(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(persistence::data_dir(app)?.join("project-files"))
}

fn path_of(app: &AppHandle, hash: &str) -> Result<PathBuf, String> {
    if !is_fingerprint(hash) {
        return Err(format!("empreinte invalide : « {hash} »"));
    }
    Ok(store(app)?.join(hash))
}

/// Range un fichier. Le même contenu n'est écrit qu'une fois.
pub fn put(app: &AppHandle, bytes: &[u8]) -> Result<String, String> {
    let hash = fingerprint(bytes);
    let path = path_of(app, &hash)?;
    if !path.exists() {
        speaker_files::write_bytes(&path, bytes)?;
    }
    Ok(hash)
}

/// `None` : le fichier n'est plus là.
pub fn get(app: &AppHandle, hash: &str) -> Result<Option<Vec<u8>>, String> {
    let path = path_of(app, hash)?;
    if !path.exists() {
        return Ok(None);
    }
    fs::read(&path).map(Some).map_err(|e| format!("{} : {e}", path.display()))
}

pub fn open(app: &AppHandle, hash: &str) -> Result<File, String> {
    File::open(path_of(app, hash)?).map_err(|e| format!("fichier du projet manquant ({e})"))
}

/// Efface les fichiers que ni un brouillon ni la bibliothèque de sons ne citent. Au lancement seulement :
/// aucun projet n'est ouvert, donc rien ne peut encore être annulé.
pub fn clean(app: &AppHandle) -> Result<(), String> {
    let store = store(app)?;
    if !store.exists() {
        return Ok(());
    }
    // Le texte brut suffit, et protège aussi les fichiers d'un brouillon illisible.
    let mut drafts = Vec::new();
    let data = persistence::data_dir(app)?;
    let sounds = data.join("sounds");
    for dir in [Some(data.join("scenes")), sounds.exists().then_some(sounds)].into_iter().flatten() {
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            drafts.push(fs::read_to_string(entry.map_err(|e| e.to_string())?.path()).unwrap_or_default());
        }
    }
    for path in unused(&store, &drafts)? {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Seuls nos fichiers comptent : un autre nom n'est pas à nous.
fn unused(store: &Path, drafts: &[String]) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for entry in fs::read_dir(store).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_fingerprint(&name) && !drafts.iter().any(|d| d.contains(&name)) {
            out.push(entry.path());
        }
    }
    Ok(out)
}

/// Les fiches de la bibliothèque. Mesures et modèles 3D se lisent à la demande,
/// par `folder`.
pub fn library(app: &AppHandle) -> Result<Equipment, String> {
    Ok(Equipment {
        speakers: persistence::list(app)?,
        bumpers: persistence::list(app)?,
        bumper_bars: persistence::list(app)?,
        cabinets: persistence::list(app)?,
        targets: persistence::list(app)?,
        sounds: persistence::list(app)?,
        ..Default::default()
    })
}

/// Empreintes des modèles 3D, des ballons et des relevés : leurs fichiers ne changent pas une fois
/// écrits, sauf si l'on importe une pièce à leur place.
#[derive(Default)]
pub struct FilePrints(Mutex<HashMap<PathBuf, String>>);

fn print_of(app: &AppHandle, path: &Path) -> Result<String, String> {
    let prints = app.state::<FilePrints>();
    let mut prints = prints.0.lock().map_err(|e| e.to_string())?;
    if let Some(known) = prints.get(path) {
        return Ok(known.clone());
    }
    let print = fingerprint(&fs::read(path).map_err(|e| format!("{} : {e}", path.display()))?);
    prints.insert(path.to_path_buf(), print.clone());
    Ok(print)
}

/// Ce fichier vient d'être remplacé.
pub fn forget_print(app: &AppHandle, path: &Path) {
    if let Ok(mut prints) = app.state::<FilePrints>().0.lock() {
        prints.remove(path);
    }
}

/// Le dossier complet d'une enceinte de la bibliothèque, pour l'envoyer ou le comparer :
/// ses relevés entiers et son modèle 3D d'origine. Un fichier absent a une empreinte vide.
pub fn full_folder(app: &AppHandle, id: &str) -> Result<Option<Folder>, String> {
    let data = speaker_files::load(app, id)?;
    if data.is_empty() {
        return Ok(None);
    }
    let print = |path: PathBuf| print_of(app, &path).inspect_err(|e| eprintln!("{e}")).unwrap_or_default();
    let mut sets = std::collections::BTreeMap::new();
    for m in &data.measurements {
        sets.insert(m.id.clone(), print(speaker_files::set_path(app, id, &m.id)?));
    }
    let mesh = match &data.mesh {
        Some(m) => Some(EmbeddedMesh { source: print(speaker_files::mesh_path(app, id, &m.file)?), light: None }),
        None => None,
    };
    let balloons = data.balloons.as_ref().map(|b| speaker_files::balloons_path(app, id, &b.file)).transpose()?.map(print);
    Ok(Some(Folder { data, sets, mesh, balloons }))
}

/// Le dossier d'une enceinte de la bibliothèque, prêt à être embarqué : ses relevés
/// réduits sont rangés dans `project-files/`. `None` : ni mesure, ni ballon, ni modèle 3D.
pub fn folder(app: &AppHandle, id: &str) -> Result<Option<Folder>, String> {
    let data = speaker_files::load(app, id)?;
    if data.is_empty() {
        return Ok(None);
    }
    let mut sets = std::collections::BTreeMap::new();
    for m in &data.measurements {
        let reduced = speaker_files::open_set(app, id, &m.id)?.reduced(m.is_low())?;
        sets.insert(m.id.clone(), put(app, &reduced)?);
    }
    let print = |file: &str| print_of(app, &speaker_files::mesh_path(app, id, file)?);
    // Sans son modèle 3D, l'enceinte se calcule quand même : une boîte la montre.
    let mesh = data.mesh.as_ref().and_then(|m| print(&m.file).inspect_err(|e| eprintln!("{e}")).ok());
    let balloons = match &data.balloons {
        Some(b) => {
            let from = speaker_files::balloons_path(app, id, &b.file)?;
            let hash = print_of(app, &from)?;
            // Le fichier peut être lourd : on ne le recopie que s'il n'y est pas.
            if !path_of(app, &hash)?.exists() {
                put(app, &fs::read(&from).map_err(|e| format!("{} : {e}", from.display()))?)?;
            }
            Some(hash)
        }
        None => None,
    };
    Ok(Some(Folder { data, sets, mesh: mesh.map(|source| EmbeddedMesh { source, light: None }), balloons }))
}

/// Les ballons déjà fabriqués depuis le lancement, par fiche et relevés : leur description, et
/// leur empreinte dans `project-files/`.
#[derive(Default)]
pub struct MadeBalloons(Mutex<HashMap<String, (BalloonFile, String)>>);

/// Fabrique le ballon d'une enceinte d'un projet, dont les relevés sont dans `project-files/`.
pub fn made_balloon(app: &AppHandle, subject: &Subject, data: &SpeakerData, sets: &BTreeMap<String, String>) -> Result<(BalloonFile, String), String> {
    let used = data.measurements.iter().filter(|m| m.prediction_hz.is_some());
    let from: Vec<&String> = used.filter_map(|m| sets.get(&m.id)).collect();
    // L'identifiant et le nom sont écrits dans le fichier.
    let key = format!("{} {} {} {from:?}", subject.id(), subject.name(), subject.balloon_basis(data)?);
    let made = app.state::<MadeBalloons>();
    let mut made = made.0.lock().map_err(|e| e.to_string())?;
    if let Some(known) = made.get(&key) {
        if path_of(app, &known.1)?.exists() {
            return Ok(known.clone());
        }
    }
    let (file, bytes) = subject.make_balloon(data, |set| {
        let hash = sets.get(&set.id).ok_or_else(|| format!("le relevé « {} » manque", set.name))?;
        let mut file = Reader::open(open(app, hash)?)?;
        file.for_balloon(set)
    })?;
    let new = (file, put(app, &bytes)?);
    made.insert(key, new.clone());
    Ok(new)
}

/// Donne un ballon à chaque enceinte du projet qui en attend un. Rend ce qui a échoué.
pub fn give_balloons(app: &AppHandle, equipment: &mut Equipment) -> Vec<String> {
    let kept = |hash: &str| path_of(app, hash).is_ok_and(|p| p.exists());
    equipment.give_balloons(kept, |subject, data, sets| made_balloon(app, subject, data, sets))
}

/// Complète le matériel depuis `extra`, puis depuis la bibliothèque.
pub fn complete(app: &AppHandle, equipment: &mut Equipment, needs: &Needs, extra: Option<&Equipment>) -> Result<(), String> {
    if let Some(extra) = extra {
        equipment.complete(needs, extra, |id| Ok(extra.folder(id).cloned()))?;
    }
    equipment.complete(needs, &library(app)?, |id| folder(app, id))
}

/// Complète les fiches seules : assez pour la statique.
pub fn complete_sheets(app: &AppHandle, equipment: &mut Equipment, needs: &Needs) -> Result<(), String> {
    equipment.complete(needs, &library(app)?, |_| Ok(None))
}

/// La scène telle qu'elle s'enregistre : tout son matériel, rien de plus.
pub fn packed(app: &AppHandle, mut scene: Scene) -> Result<Scene, String> {
    let needs = Needs::of(&scene);
    // Une pièce illisible n'empêche pas d'enregistrer le reste.
    if let Err(e) = complete(app, &mut scene.equipment, &needs, None) {
        eprintln!("matériel du projet : {e}");
    }
    match library(app) {
        Ok(library) => scene.equipment.prune(&needs, &library),
        // Du matériel en trop vaut mieux qu'un projet qui ne s'enregistre plus.
        Err(e) => eprintln!("bibliothèque : {e}"),
    }
    // La prédiction dira ce qui manque.
    give_balloons(app, &mut scene.equipment).iter().for_each(|e| eprintln!("ballon du projet : {e}"));
    Ok(scene)
}

/// Donne leur matériel aux brouillons enregistrés avant qu'ils l'emportent, et leurs ballons à
/// ceux d'avant les ballons.
pub fn equip_drafts(app: &AppHandle) -> Result<(), String> {
    for scene in persistence::list::<Scene>(app)? {
        let mut packed = if scene.equipment == Equipment::default() { packed(app, scene.clone())? } else { scene.clone() };
        for e in give_balloons(app, &mut packed.equipment) {
            eprintln!("projet « {} » : {e}", scene.name);
        }
        if packed != scene {
            persistence::save(app, &packed)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleaning_keeps_what_a_draft_cites_and_what_is_not_ours() {
        let dir = std::env::temp_dir().join(format!("project-files-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let [cited, lost] = [b"cited", b"-lost"].map(|b| fingerprint(b));
        for name in [cited.as_str(), lost.as_str(), "notes.txt"] {
            fs::write(dir.join(name), "").unwrap();
        }
        let found = unused(&dir, &[format!("{{\"light\": \"{cited}\"}}")]).unwrap();
        assert_eq!(found, [dir.join(lost)]);
        fs::remove_dir_all(dir).unwrap();
    }
}
