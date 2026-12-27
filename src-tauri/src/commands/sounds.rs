//! Les morceaux de la bibliothèque. Leurs fichiers sont dans `project-files/`, avec ceux
//! des projets : les ajouter à un projet ne les recopie pas.

use super::library::announce;
use crate::{equipment, persistence};
use grappe_core::sound::{Sound, EXTENSIONS, MAX_BYTES};
use serde::Serialize;
use std::path::Path;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundImport {
    sounds: Vec<Sound>,
    /// Pourquoi les autres fichiers n'ont pas pu entrer.
    problems: Vec<String>,
}

fn import(app: &AppHandle, path: &Path) -> Result<Sound, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err(format!("fichier trop lourd, {} Mo au plus", MAX_BYTES >> 20));
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let part = |p: Option<&std::ffi::OsStr>| p.unwrap_or_default().to_string_lossy().into_owned();
    let sound = Sound::read(&part(path.file_stem()), &part(path.extension()), &bytes)?;
    equipment::put(app, &bytes)?;
    // Déjà là : il garde le nom qu'on lui a donné.
    if let Some(known) = persistence::list::<Sound>(app)?.into_iter().find(|s| s.id == sound.id) {
        return Ok(known);
    }
    persistence::save(app, &sound)?;
    Ok(sound)
}

/// Demande des fichiers et les range dans la bibliothèque. Vide si annulé.
#[tauri::command]
pub async fn import_sounds(app: AppHandle) -> Result<SoundImport, String> {
    let dialog = app.dialog().file().set_title("Ajouter des sons").add_filter("Sons", &EXTENSIONS);
    let mut out = SoundImport { sounds: Vec::new(), problems: Vec::new() };
    for file in dialog.blocking_pick_files().unwrap_or_default() {
        let path = file.into_path().map_err(|e| e.to_string())?;
        match import(&app, &path) {
            Ok(sound) => out.sounds.push(sound),
            Err(e) => out.problems.push(format!("{} : {e}", path.file_name().unwrap_or_default().to_string_lossy())),
        }
    }
    if !out.sounds.is_empty() {
        announce(&app)?;
    }
    Ok(out)
}
