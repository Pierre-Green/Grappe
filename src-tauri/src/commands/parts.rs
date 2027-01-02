//! Créer une pièce de zéro, en envoyer, en recevoir.

use super::library::announce;
use super::project::{destination, has_extension, name_of};
use super::{editor, online};
use crate::persistence::{self, Entity, EntityKind};
use crate::{equipment, speaker_files};
use grappe_core::blank::{self, NewBar, NewBumper, NewSpeaker};
use grappe_rigging::bumper::{BumperBarModel, BumperModel};
use grappe_core::equipment::Equipment;
use grappe_loudspeaker::check_id;
use grappe_core::parts::{self, Action, Choice, Family, Incoming, Key, EXTENSION};
use grappe_core::speaker::SpeakerModel;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

/// Fichier de pièces à ouvrir demandé par le système.
#[derive(Default)]
pub struct AskedParts(pub Mutex<Option<String>>);

pub fn is_parts(path: &Path) -> bool {
    has_extension(path, EXTENSION)
}

#[tauri::command]
pub fn take_asked_parts(asked: State<AskedParts>) -> Option<String> {
    asked.0.lock().unwrap().take()
}

/// Des pièces, ou un GLL dont on tire des enceintes. `None` si annulé.
#[tauri::command]
pub async fn pick_parts(app: AppHandle) -> Result<Option<PathBuf>, String> {
    let dialog = app.dialog().file().set_title("Importer des pièces").add_filter("Pièces et GLL d'EASE", &[&[EXTENSION], super::gll::EXTENSIONS].concat());
    dialog.blocking_pick_file().map(|f| f.into_path().map_err(|e| e.to_string())).transpose()
}

/// Écrit ces pièces dans un fichier choisi par l'utilisateur. `None` si annulé.
#[tauri::command]
pub async fn send_parts(app: AppHandle, keys: Vec<Key>, name: String) -> Result<Option<PathBuf>, String> {
    let gathered = parts::gather(&equipment::library(&app)?, &keys, |id| equipment::full_folder(&app, id))?;
    let mut places = HashMap::new();
    for folder in &gathered.folders {
        places.extend(speaker_files::places(&app, folder)?);
    }
    // Avant de demander où écrire : l'échec se dit tout de suite.
    if let Some(missing) = places.values().find(|p| !p.exists()) {
        return Err(format!("un fichier de cette enceinte manque sur le disque : {}", missing.display()));
    }
    let Some(path) = destination(&app, "Envoyer des pièces", &name, "Pièces", EXTENSION)? else { return Ok(None) };
    speaker_files::write(&path, |file| {
        parts::write(file, &gathered, |hash| {
            let path = places.get(hash).ok_or("fichier inconnu")?;
            fs::read(path).map_err(|e| format!("{} : {e}", path.display()))
        })
    })?;
    Ok(Some(path))
}

fn open(path: &Path) -> Result<BufReader<File>, String> {
    File::open(path).map(BufReader::new).map_err(|e| e.to_string())
}

/// Le fichier vérifié en entier, et chaque pièce face à la bibliothèque.
fn examine(app: &AppHandle, path: &Path) -> Result<(Equipment, Vec<Incoming>), String> {
    let received = parts::read(open(path)?, |_, _| Ok(()))?;
    let ids = persistence::builtin_ids();
    let original = |k: &Key| ids.get(&kind_of(k.kind)).is_some_and(|known| known.contains(&k.id));
    let found = parts::compare(&received, &equipment::library(app)?, original, |id| equipment::full_folder(app, id))?;
    Ok((received, found))
}

fn kind_of(family: Family) -> EntityKind {
    match family {
        Family::Speakers => EntityKind::Speakers,
        Family::Cabinets => EntityKind::Cabinets,
        Family::Bumpers => EntityKind::Bumpers,
        Family::BumperBars => EntityKind::BumperBars,
    }
}

/// Ne change rien : montre ce que contient le fichier.
#[tauri::command(async)]
pub fn preview_parts(app: AppHandle, path: PathBuf) -> Result<Vec<Incoming>, String> {
    let (_, found) = examine(&app, &path).map_err(|e| format!("« {} » ne s'ouvre pas : {e}", name_of(&path)))?;
    if online::recognize(&app, &path, &found)? {
        announce(&app)?;
    }
    Ok(found)
}

#[tauri::command(async)]
pub fn import_parts(app: AppHandle, path: PathBuf, choices: Vec<Choice>) -> Result<(), String> {
    // La bibliothèque a pu changer depuis l'aperçu : tout se revérifie avant d'écrire.
    let (received, found) = examine(&app, &path)?;
    let library = equipment::library(&app)?;
    for c in &choices {
        let known = found.iter().find(|i| i.key == c.key).ok_or("ce choix ne correspond à aucune pièce du fichier")?;
        match &c.action {
            Action::Take if !known.replaceable => {
                return Err(format!("« {} » ne peut pas remplacer la pièce de la bibliothèque", known.name));
            }
            Action::Copy { new_id } => {
                check_id(new_id)?;
                if has(&library, new_id) {
                    return Err("cet identifiant est déjà pris".into());
                }
            }
            _ => {}
        }
    }
    let new = parts::settle(received, &choices)?;

    // Un éditeur ouvert enregistrerait l'ancienne version par-dessus.
    for c in choices.iter().filter(|c| c.action == Action::Take) {
        if let Some(window) = editor::find(&app, kind_of(c.key.kind), &c.key.id) {
            window.destroy().map_err(|e| e.to_string())?;
        }
    }
    // Les fichiers lourds d'abord, la fiche en dernier : une coupure ne laisse pas de
    // pièce à moitié arrivée dans la liste.
    let mut places: HashMap<String, Vec<PathBuf>> = HashMap::new();
    for folder in &new.folders {
        for (hash, place) in speaker_files::places(&app, folder)? {
            places.entry(hash).or_default().push(place);
        }
    }
    parts::read(open(&path)?, |hash, bytes| {
        for place in places.get(hash).into_iter().flatten() {
            equipment::forget_print(&app, place);
            speaker_files::write_bytes(place, bytes)?;
        }
        Ok(())
    })?;
    // Une enceinte remplacée par une version sans mesure perd les siennes, pas ses fichiers.
    let empty = |id: &str| -> Result<(), String> {
        if new.folder(id).is_none() && has(&library, id) {
            let mut data = speaker_files::load(&app, id)?;
            (data.mesh, data.measurements, data.balloons) = (None, vec![], None);
            speaker_files::save(&app, &data)?;
        }
        Ok(())
    };
    for f in &new.folders {
        speaker_files::save(&app, &f.data)?;
    }
    new.speakers.iter().try_for_each(|s| empty(&s.id))?;
    new.cabinets.iter().try_for_each(|c| empty(&c.id))?;
    save_all(&app, &new.speakers)?;
    save_all(&app, &new.cabinets)?;
    save_all(&app, &new.bumper_bars)?;
    save_all(&app, &new.bumpers)?;
    let settled = choices.into_iter().map(|c| match c.action {
        Action::Copy { new_id } => new_id,
        Action::Skip | Action::Take => c.key.id,
    });
    // Les pièces sont là : au pire, la prochaine version ne sera pas signalée.
    if let Err(e) = online::settled(&app, &path, settled) {
        eprintln!("gll-online.json : {e}");
    }
    for id in new.speakers.iter().map(|s| &s.id).chain(new.cabinets.iter().map(|c| &c.id)) {
        app.emit("speaker-data-saved", id).map_err(|e| e.to_string())?;
    }
    announce(&app)
}

fn has(library: &Equipment, id: &str) -> bool {
    library.speakers.iter().any(|p| p.id == id)
        || library.cabinets.iter().any(|p| p.id == id)
        || library.bumpers.iter().any(|p| p.id == id)
        || library.bumper_bars.iter().any(|p| p.id == id)
}

/// La fiche d'une pièce d'origine est déjà la même : seules ses mesures sont entrées.
fn save_all<T: Entity>(app: &AppHandle, parts: &[T]) -> Result<(), String> {
    let ids = persistence::builtin_ids();
    let original = |id: &str| ids.get(&T::KIND).is_some_and(|known| known.iter().any(|k| k == id));
    parts.iter().filter(|p| !original(p.id())).try_for_each(|p| persistence::save(app, p))
}

fn fresh(app: &AppHandle, id: &str) -> Result<(), String> {
    check_id(id)?;
    if has(&equipment::library(app)?, id) { Err("cet identifiant est déjà pris".into()) } else { Ok(()) }
}

#[tauri::command(async)]
pub fn create_speaker(app: AppHandle, speaker: NewSpeaker) -> Result<(), String> {
    fresh(&app, &speaker.id)?;
    persistence::save(&app, &blank::speaker(&speaker)?)?;
    announce(&app)
}

/// `on` : l'enceinte sur laquelle il se goupille.
#[tauri::command(async)]
pub fn create_bumper(app: AppHandle, bumper: NewBumper, on: String) -> Result<(), String> {
    fresh(&app, &bumper.id)?;
    persistence::save(&app, &blank::bumper(&bumper, &persistence::load::<SpeakerModel>(&app, &on)?)?)?;
    announce(&app)
}

/// `on` : le bumper où elle se goupille. S'il est à l'utilisateur et n'a pas de barre,
/// il prend celle-ci.
#[tauri::command(async)]
pub fn create_bumper_bar(app: AppHandle, bar: NewBar, on: String) -> Result<(), String> {
    fresh(&app, &bar.id)?;
    let mut bumper: BumperModel = persistence::load(&app, &on)?;
    let new = blank::bumper_bar(&bar, &bumper)?;
    let alone = bumper.bar(&persistence::list::<BumperBarModel>(&app)?).is_none();
    persistence::save(&app, &new)?;
    let original = persistence::builtin_ids().get(&EntityKind::Bumpers).is_some_and(|ids| ids.contains(&on));
    if alone && !original {
        bumper.bumper_bar_id = Some(new.id);
        persistence::save(&app, &bumper)?;
    }
    announce(&app)
}
