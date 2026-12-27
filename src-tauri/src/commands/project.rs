//! Les projets rangés par l'utilisateur, dans des fichiers qu'il peut envoyer.

use super::library::announce;
use crate::{equipment, persistence, speaker_files};
use grappe_core::scene::Scene;
use grappe_core::equipment::{Difference, Equipment, Needs};
use grappe_core::project::{self, EXTENSION};
use grappe_core::sound::Sound;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, State};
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

/// Demande où écrire un fichier, extension comprise. `None` si annulé.
pub fn destination(app: &AppHandle, title: &str, name: &str, what: &str, extension: &str) -> Result<Option<PathBuf>, String> {
    // « / » et « : » séparent des dossiers.
    let name = format!("{}.{extension}", name.replace(['/', '\\', ':'], "-"));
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
/// n'est pas touchée, sauf pour les morceaux d'un projet d'avant : elle les reçoit.
#[tauri::command(async)]
pub fn open_project_file(app: AppHandle, path: PathBuf) -> Result<Scene, String> {
    let name = name_of(&path);
    let open = || {
        let file = File::open(&path).map_err(|e| e.to_string())?;
        let mut found = Vec::new();
        let keep = |hash: &str, bytes: &[u8]| {
            found.push(hash.to_string());
            equipment::put(&app, bytes).map(drop)
        };
        let mut scene = project::read(BufReader::new(file), &name, keep)?;
        if let Err(e) = keep_sounds(&app, &scene.equipment.sounds, &found) {
            eprintln!("sons du projet « {name} » : {e}");
        }
        // Un échec n'empêche pas d'ouvrir : la prédiction le dira.
        for e in equipment::give_balloons(&app, &mut scene.equipment) {
            eprintln!("projet « {name} » : {e}");
        }
        Ok(scene)
    };
    open().map_err(|e: String| format!("« {name} » ne s'ouvre pas : {e}"))
}

/// Range dans la bibliothèque les morceaux dont le fichier était dans le projet : il ne les
/// emportera plus au prochain enregistrement, et ils seraient perdus.
fn keep_sounds(app: &AppHandle, sounds: &[Sound], found: &[String]) -> Result<(), String> {
    let known = persistence::list::<Sound>(app)?;
    let new: Vec<_> = sounds.iter().filter(|s| found.contains(&s.id) && !known.iter().any(|k| k.id == s.id)).collect();
    new.iter().try_for_each(|s| persistence::save(app, *s))?;
    if new.is_empty() { Ok(()) } else { announce(app) }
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
