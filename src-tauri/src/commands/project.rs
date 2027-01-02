//! Les projets rangés par l'utilisateur, dans des fichiers qu'il peut envoyer.

use crate::{equipment, persistence, speaker_files};
use grappe_core::scene::Scene;
use grappe_core::equipment::{Difference, Equipment, Needs};
use grappe_core::project::{self, EXTENSION};
use serde::Serialize;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

/// Projet à ouvrir demandé par le système : un double clic dans le Finder.
#[derive(Default)]
pub struct AskedFile(pub Mutex<Option<String>>);

pub fn is_project(path: &Path) -> bool {
    has_extension(path, EXTENSION)
}

pub fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(extension))
}

#[tauri::command]
pub fn take_asked_file(asked: State<AskedFile>) -> Option<String> {
    asked.0.lock().unwrap().take()
}

pub fn name_of(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// `None` si annulé.
#[tauri::command]
pub async fn pick_project(app: AppHandle) -> Result<Option<PathBuf>, String> {
    let dialog = app.dialog().file().set_title("Ouvrir un projet").add_filter("Projet", &[EXTENSION]);
    dialog.blocking_pick_file().map(|f| f.into_path().map_err(|e| e.to_string())).transpose()
}

/// Où enregistrer le projet. `None` si annulé.
#[tauri::command]
pub async fn pick_project_destination(app: AppHandle, name: String) -> Result<Option<PathBuf>, String> {
    destination(&app, "Enregistrer le projet", &name, "Projet", EXTENSION)
}

/// « / » et « : » séparent des dossiers.
fn file_name(name: &str, extension: &str) -> String {
    format!("{}.{extension}", name.replace(['/', '\\', ':'], "-"))
}

/// Demande où écrire un fichier, extension comprise. `None` si annulé.
pub fn destination(app: &AppHandle, title: &str, name: &str, what: &str, extension: &str) -> Result<Option<PathBuf>, String> {
    let name = file_name(name, extension);
    let dialog = app.dialog().file().set_title(title).set_file_name(name).add_filter(what, &[extension]);
    let Some(file) = dialog.blocking_save_file() else { return Ok(None) };
    let path = file.into_path().map_err(|e| e.to_string())?;
    if has_extension(&path, extension) {
        return Ok(Some(path));
    }
    let mut full = path.into_os_string();
    full.push(format!(".{extension}"));
    Ok(Some(full.into()))
}

/// Le nom du fichier fait foi, dans le projet aussi.
#[tauri::command(async)]
pub fn save_project_file(app: AppHandle, path: PathBuf, mut scene: Scene) -> Result<(), String> {
    scene.name = name_of(&path);
    let scene = equipment::packed(&app, scene)?;
    speaker_files::write(&path, |file| project::write(file, &scene, |hash| equipment::get(&app, hash)))
}

/// Lit un projet, et donne un ballon aux enceintes qui n'en ont pas : les projets d'avant les
/// ballons se convertissent ici, et leur fichier au prochain enregistrement. La bibliothèque
/// n'est pas touchée : ses fichiers vont avec ceux des autres projets.
#[tauri::command(async)]
pub fn open_project_file(app: AppHandle, path: PathBuf) -> Result<Scene, String> {
    let name = name_of(&path);
    let open = || {
        let file = File::open(&path).map_err(|e| e.to_string())?;
        let keep = |_: &str, bytes: &[u8]| equipment::put(&app, bytes).map(drop);
        let mut scene = project::read(BufReader::new(file), &name, keep)?;
        // Un échec n'empêche pas d'ouvrir : la prédiction le dira.
        for e in equipment::give_balloons(&app, &mut scene.equipment) {
            eprintln!("projet « {name} » : {e}");
        }
        Ok(scene)
    };
    open().map_err(|e: String| format!("« {name} » ne s'ouvre pas : {e}"))
}

/// Ajoute au matériel ce que la scène utilise et qui y manque, pris dans `extra`
/// (le projet d'où viennent des grappes) puis dans la bibliothèque.
#[tauri::command(async)]
pub fn equip_project(app: AppHandle, scene: Scene, extra: Option<Equipment>) -> Result<Equipment, String> {
    let needs = Needs::of(&scene);
    let mut own = scene.equipment;
    equipment::complete(&app, &mut own, &needs, extra.as_ref())?;
    equipment::give_balloons(&app, &mut own);
    Ok(own)
}

/// Les pièces du projet dont la bibliothèque a une autre version.
#[tauri::command(async)]
pub fn compare_equipment(app: AppHandle, equipment: Equipment) -> Result<Vec<Difference>, String> {
    equipment.differences(&equipment::library(&app)?, |id| equipment::folder(&app, id))
}

/// Prend la version de la bibliothèque pour ces pièces.
#[tauri::command(async)]
pub fn update_equipment(app: AppHandle, mut equipment: Equipment, ids: Vec<String>) -> Result<Equipment, String> {
    equipment.update(&ids, &equipment::library(&app)?, |id| equipment::folder(&app, id))?;
    equipment::give_balloons(&app, &mut equipment);
    Ok(equipment)
}

/// Un projet d'avant, gardé par l'application faute de fichier, et le fichier qu'il a maintenant.
#[derive(Serialize)]
pub struct MovedDraft {
    id: String,
    path: PathBuf,
}

#[derive(Default, Serialize)]
pub struct MovedDrafts {
    files: Vec<MovedDraft>,
    /// Ceux qui n'ont pas pu s'écrire : on réessaiera au prochain lancement.
    problems: Vec<String>,
}

/// Un nom libre dans ce dossier : on n'écrase jamais un fichier de l'utilisateur.
fn free(folder: &Path, name: &str) -> PathBuf {
    let name = if name.trim().is_empty() { "Projet" } else { name.trim() };
    let numbered = (2..).map(|n| format!("{name} {n}"));
    std::iter::once(name.to_string()).chain(numbered).map(|n| folder.join(file_name(&n, EXTENSION))).find(|p| !p.exists()).expect("il reste un numéro")
}

/// L'application gardait les projets sans fichier. Chacun en reçoit un, dans Documents/Grappe.
#[tauri::command(async)]
pub fn move_drafts(app: AppHandle) -> Result<MovedDrafts, String> {
    let mut out = MovedDrafts::default();
    let drafts = persistence::drafts(&app)?;
    if drafts.is_empty() {
        return Ok(out);
    }
    let folder = app.path().document_dir().or_else(|_| app.path().home_dir()).map_err(|e| e.to_string())?.join("Grappe");
    for (sheet, scene) in drafts {
        let (id, name) = (scene.id.clone(), scene.name.clone());
        let path = free(&folder, &name);
        // La fiche d'origine ne bouge qu'une fois le fichier écrit.
        match save_project_file(app.clone(), path.clone(), scene).and_then(|()| persistence::retire_draft(&app, &sheet)) {
            Ok(()) => out.files.push(MovedDraft { id, path }),
            Err(e) => out.problems.push(format!("« {name} » : {e}")),
        }
    }
    Ok(out)
}

/// Formats lus par `src/lib/loadMesh.ts`.
const SCENERY_EXTENSIONS: [&str; 4] = ["glb", "obj", "stl", "3mf"];
/// Le modèle passe en entier dans la mémoire de l'interface.
const MAX_SCENERY_BYTES: u64 = 300 << 20;

/// Modèles 3D à poser dans la salle. Vide si annulé.
#[tauri::command]
pub async fn pick_scenery(app: AppHandle) -> Result<Vec<PathBuf>, String> {
    let dialog = app.dialog().file().set_title("Importer des modèles 3D").add_filter("Modèle 3D", &SCENERY_EXTENSIONS);
    dialog.blocking_pick_files().unwrap_or_default().into_iter().map(|f| f.into_path().map_err(|e| e.to_string())).collect()
}

/// Le fichier d'origine, que l'interface allège avant de le ranger dans le projet.
#[tauri::command(async)]
pub fn read_scenery(path: PathBuf) -> Result<Response, String> {
    if !SCENERY_EXTENSIONS.iter().any(|e| has_extension(&path, e)) {
        return Err("fichier GLB, OBJ, STL ou 3MF attendu".into());
    }
    let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if size > MAX_SCENERY_BYTES {
        return Err(format!("fichier trop lourd : {} Mo, 300 au plus", size >> 20));
    }
    std::fs::read(&path).map(Response::new).map_err(|e| e.to_string())
}

/// Range un modèle 3D allégé par l'interface ; rend son empreinte.
#[tauri::command(async)]
pub fn store_project_file(app: AppHandle, request: Request<'_>) -> Result<String, String> {
    match request.body() {
        InvokeBody::Raw(bytes) => equipment::put(&app, bytes),
        InvokeBody::Json(_) => Err("contenu binaire attendu".into()),
    }
}

#[tauri::command(async)]
pub fn read_project_file(app: AppHandle, hash: String) -> Result<Response, String> {
    equipment::get(&app, &hash)?.map(Response::new).ok_or_else(|| "ce fichier n'est plus dans le projet".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_never_takes_the_place_of_a_file() {
        let dir = std::env::temp_dir().join(format!("grappe-libre-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(free(&dir, "Salle 1/2"), dir.join("Salle 1-2.grappe"));
        for taken in ["Salle.grappe", "Salle 2.grappe"] {
            std::fs::write(dir.join(taken), "").unwrap();
        }
        assert_eq!(free(&dir, "Salle"), dir.join("Salle 3.grappe"));
        assert_eq!(free(&dir, " "), dir.join("Projet.grappe"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
