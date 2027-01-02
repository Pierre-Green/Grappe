//! Commandes Tauri : fines, elles ne font qu'appeler `grappe-core` et la
//! persistance, puis sérialiser en JSON (brief §1).

pub mod acoustics;
pub mod editor;
pub mod examples;
pub mod gll;
pub mod library;
pub mod listening;
pub mod loudspeaker;
pub mod measure;
pub mod online;
pub mod parts;
pub mod project;
pub mod rigging;
pub mod sounds;
pub mod update;
pub mod waves;

use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

/// Écrit un JSON là où l'utilisateur le demande. Rend le chemin retenu, ou
/// `None` s'il a annulé : un geste délibéré n'est pas une erreur.
///
/// Bloquant : à n'appeler que depuis une commande `async`.
fn save_json(
    app: &AppHandle,
    title: &str,
    file_name: &str,
    content: &impl Serialize,
) -> Result<Option<String>, String> {
    // Indenté : ces fichiers sont faits pour être lus par un tiers.
    let json = serde_json::to_string_pretty(content).map_err(|e| e.to_string())?;
    let dialog = app.dialog().file().set_title(title).set_file_name(file_name);
    let Some(file) = dialog.add_filter("JSON", &["json"]).blocking_save_file() else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| format!("écriture impossible : {e}"))?;
    Ok(Some(path.to_string_lossy().into_owned()))
}
