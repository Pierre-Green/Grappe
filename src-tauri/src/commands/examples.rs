//! Les projets d'exemple, dans le dossier `projects/` du dépôt. Ils se lisent au même endroit que les
//! GLL et les graines (`online.rs`). On en enregistre une copie où l'on veut, et elle s'ouvre comme
//! n'importe quel projet : rien ne la relie ensuite à l'exemple.

use super::online::{clean_name, known, teller, Failure, Place};
use super::project::is_project;
use crate::speaker_files;
use grappe_core::project::MAX_FILE_BYTES;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, State};

const FOLDER: &str = "projects";
/// Écouté par `ExamplesDialog.vue` : la part téléchargée, de 0 à 1.
const PROGRESS: &str = "example-progress";

#[derive(Deserialize)]
struct Shelf {
    format: u32,
    files: Vec<Example>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Example {
    id: String,
    name: String,
    description: String,
    file: String,
    bytes: u64,
    sha256: String,
    /// Les enceintes qu'il utilise.
    speakers: Vec<String>,
}

/// La dernière liste lue, et l'exemple téléchargé en attendant qu'on dise où l'enregistrer.
#[derive(Default)]
pub struct Examples {
    list: Mutex<Vec<Example>>,
    received: Mutex<Option<(String, Vec<u8>)>>,
}

/// Une version de Grappe sans ce dossier n'a pas d'exemple.
async fn read(place: &Place) -> Result<Vec<Example>, String> {
    let shelf: Shelf = match place.manifest(&["manifest.json"]).await {
        Err(Failure::Absent) => return Ok(vec![]),
        read => read?,
    };
    known(shelf.format)?;
    match shelf.files.iter().find(|f| !clean_name(&f.file) || !is_project(Path::new(&f.file)) || f.bytes > MAX_FILE_BYTES) {
        Some(f) => Err(format!("« {} » : fichier invalide", f.name)),
        None => Ok(shelf.files),
    }
}

#[tauri::command]
pub async fn list_examples(app: AppHandle, examples: State<'_, Examples>) -> Result<Vec<Example>, String> {
    let found = read(&Place::of(&app, FOLDER)?).await?;
    *examples.list.lock().map_err(|e| e.to_string())? = found.clone();
    Ok(found)
}

/// Télécharge un exemple de la liste et le vérifie. `save_example` l'enregistre ensuite.
#[tauri::command]
pub async fn download_example(app: AppHandle, examples: State<'_, Examples>, id: String) -> Result<(), String> {
    let wanted = examples.list.lock().map_err(|e| e.to_string())?.iter().find(|e| e.id == id).cloned();
    let e = wanted.ok_or("cet exemple n'est plus dans la liste")?;
    // Déjà là : on avait annulé au moment de l'enregistrer.
    if examples.received.lock().map_err(|e| e.to_string())?.as_ref().is_some_and(|(held, _)| *held == e.sha256) {
        return Ok(());
    }
    let bytes = Place::of(&app, FOLDER)?.download(&[&e.file], &e.name, e.bytes, &e.sha256, teller(&app, PROGRESS, e.bytes)).await?;
    *examples.received.lock().map_err(|e| e.to_string())? = Some((e.sha256, bytes));
    Ok(())
}

/// Écrit l'exemple téléchargé à l'endroit choisi.
#[tauri::command(async)]
pub fn save_example(examples: State<Examples>, path: PathBuf) -> Result<(), String> {
    let mut received = examples.received.lock().map_err(|e| e.to_string())?;
    let (_, bytes) = received.as_ref().ok_or("cet exemple n'est pas téléchargé")?;
    speaker_files::write_bytes(&path, bytes)?;
    *received = None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le dossier du dépôt est celui que liront les applications publiées. La taille et
    /// l'empreinte, qui changent dès qu'on ouvre un exemple pour le retoucher, sont vérifiées par la CI.
    #[test]
    fn the_repository_examples_open() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(FOLDER);
        let found = tauri::async_runtime::block_on(read(&Place::Folder(root.clone()))).unwrap();
        assert!(!found.is_empty());
        for e in found {
            let raw = std::fs::read(root.join(&e.file)).unwrap();
            grappe_core::project::read_scene(&raw, &e.name).unwrap_or_else(|problem| panic!("{} : {problem}", e.name));
        }
    }

    #[test]
    fn a_version_without_examples_has_none() {
        let nowhere = std::env::temp_dir().join("grappe-exemples-absents");
        assert!(tauri::async_runtime::block_on(read(&Place::Folder(nowhere))).unwrap().is_empty());
    }
}
