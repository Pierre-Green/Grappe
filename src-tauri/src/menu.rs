//! Le menu natif. Il ne fait que transmettre : chaque entrée envoie son
//! identifiant à l'interface, qui sait quel projet est ouvert. Seuls les outils
//! s'ouvrent d'ici, chacun dans sa fenêtre.

use crate::commands::parts::{is_parts, AskedParts};
use crate::commands::project::AskedFile;
use crate::tools;
use serde::Deserialize;
use tauri::menu::{AboutMetadata, IsMenuItem, Menu, MenuItem, PredefinedMenuItem as Native, Submenu, WINDOW_SUBMENU_ID};
use tauri::{AppHandle, Emitter, Manager, State, Wry};

/// Écouté par `useAppMenu.ts`, qui connaît les mêmes identifiants.
const EVENT: &str = "menu";
const RECENT: &str = "recent:";
const DRAFT: &str = "draft:";
const SHOW_LOADS: &str = "show-loads";
const SHOW_WST: &str = "show-wst";
const SHOW_LIBRARY: &str = "show-library";

/// Ce qui suit le projet ouvert.
pub struct ProjectMenu {
    recent: Submenu<Wry>,
    drafts: Submenu<Wry>,
    needs_project: Vec<MenuItem<Wry>>,
    /// Un fichier se supprime dans le Finder.
    delete: MenuItem<Wry>,
}

fn item(app: &AppHandle, id: &str, text: &str, keys: Option<&str>) -> tauri::Result<MenuItem<Wry>> {
    MenuItem::with_id(app, id, text, true, keys)
}

pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let line = || Native::separator(app);
    let recent = Submenu::new(app, "Projets récents", false)?;
    let drafts = Submenu::new(app, "Projets sans fichier", false)?;
    let save = item(app, "project-save", "Enregistrer", Some("CmdOrCtrl+S"))?;
    let save_as = item(app, "project-saveAs", "Enregistrer sous…", Some("CmdOrCtrl+Shift+S"))?;
    let settings = item(app, "project-settings", "Réglages du projet", Some("CmdOrCtrl+,"))?;
    let delete = item(app, "project-delete", "Supprimer le projet…", None)?;
    let file = Submenu::with_items(app, "Fichier", true, &[
        &item(app, "project-new", "Nouveau projet", Some("CmdOrCtrl+N"))?,
        &item(app, "project-open", "Ouvrir…", Some("CmdOrCtrl+O"))?,
        &recent,
        &drafts,
        &line()?,
        &item(app, "library-import", "Importer des pièces…", None)?,
        &line()?,
        &save,
        &save_as,
        &line()?,
        &settings,
        &line()?,
        &delete,
        &line()?,
        &Native::close_window(app, Some("Fermer la fenêtre"))?,
    ])?;
    // Annuler et rétablir passent par l'historique de l'application ; le reste agit
    // sur le texte, et sans lui copier et coller ne marchent pas sous macOS.
    let edit = Submenu::with_items(app, "Édition", true, &[
        &item(app, "undo", "Annuler", Some("CmdOrCtrl+Z"))?,
        &item(app, "redo", "Rétablir", Some("CmdOrCtrl+Shift+Z"))?,
        &line()?,
        &Native::cut(app, Some("Couper"))?,
        &Native::copy(app, Some("Copier"))?,
        &Native::paste(app, Some("Coller"))?,
        &Native::select_all(app, Some("Tout sélectionner"))?,
    ])?;
    let loads = item(app, SHOW_LOADS, "Afficher les charges dimensionnantes", None)?;
    let toolbox = Submenu::with_items(app, "Outils", true, &[
        &item(app, SHOW_LIBRARY, "Bibliothèque", Some("CmdOrCtrl+L"))?,
        &line()?,
        &loads,
        &item(app, SHOW_WST, "Calculette WST", None)?,
    ])?;
    let left = item(app, "view-left", "Afficher ou masquer le panneau de gauche", Some("CmdOrCtrl+Alt+G"))?;
    let right = item(app, "view-right", "Afficher ou masquer le panneau de réglages", Some("CmdOrCtrl+Alt+R"))?;
    let view = Submenu::with_items(app, "Présentation", true, &[&left, &right])?;
    let window = Submenu::with_id_and_items(app, WINDOW_SUBMENU_ID, "Fenêtre", true, &[
        &Native::minimize(app, Some("Réduire"))?,
        &Native::maximize(app, Some("Agrandir"))?,
        #[cfg(target_os = "macos")]
        &Native::fullscreen(app, Some("Plein écran"))?,
    ])?;

    let name = app.config().app.windows.first().map_or("", |w| w.title.as_str()).to_uppercase();
    let about = AboutMetadata { name: Some(name.clone()), version: Some(app.package_info().version.to_string()), ..Default::default() };
    let about = Native::about(app, Some(&format!("À propos de {name}")), Some(about))?;
    let update = item(app, "update-check", "Rechercher les mises à jour…", None)?;
    let quit = Native::quit(app, Some(&format!("Quitter {name}")))?;
    #[cfg(target_os = "macos")]
    let own = Submenu::with_items(app, &name, true, &[
        &about,
        &update,
        &line()?,
        &Native::services(app, Some("Services"))?,
        &line()?,
        &Native::hide(app, Some(&format!("Masquer {name}")))?,
        &Native::hide_others(app, Some("Masquer les autres"))?,
        &Native::show_all(app, Some("Tout afficher"))?,
        &line()?,
        &quit,
    ])?;
    #[cfg(target_os = "macos")]
    let menus: [&dyn IsMenuItem<Wry>; 6] = [&own, &file, &edit, &view, &toolbox, &window];
    #[cfg(not(target_os = "macos"))]
    let help = {
        file.append(&quit)?;
        Submenu::with_items(app, "Aide", true, &[&update, &about])?
    };
    #[cfg(not(target_os = "macos"))]
    let menus: [&dyn IsMenuItem<Wry>; 6] = [&file, &edit, &view, &toolbox, &window, &help];

    app.set_menu(Menu::with_items(app, &menus)?)?;
    app.manage(ProjectMenu { recent, drafts, needs_project: vec![save, save_as, settings, loads, left, right], delete });
    app.on_menu_event(|app, event| dispatch(app, event.id().as_ref()));
    Ok(())
}

fn dispatch(app: &AppHandle, id: &str) {
    match id {
        SHOW_LOADS => return tools::open(app, tools::LOADS),
        SHOW_WST => return tools::open(app, tools::WST),
        SHOW_LIBRARY => return tools::open(app, tools::LIBRARY),
        "library-import" => return tools::show_library(app, "import"),
        _ => {}
    }
    let windows = app.webview_windows();
    // Annuler vise la fenêtre où l'on travaille, le projet la fenêtre principale.
    let target = if id == "undo" || id == "redo" {
        windows.values().find(|w| w.is_focused().unwrap_or(false))
    } else if ["project-", "view-", "update-", RECENT, DRAFT].iter().any(|p| id.starts_with(p)) {
        windows.get("main")
    } else {
        None
    };
    let Some(window) = target else { return };
    if window.label() == "main" {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    let _ = window.emit_to(window.label(), EVENT, id);
}

/// Le système demande d'ouvrir un projet, ou un fichier de pièces. S'il démarre à peine, l'interface le
/// trouvera en arrivant.
pub fn ask_file(app: &AppHandle, path: String) {
    if is_parts(path.as_ref()) {
        *app.state::<AskedParts>().0.lock().unwrap() = Some(path);
        return tools::show_library(app, "asked");
    }
    *app.state::<AskedFile>().0.lock().unwrap() = Some(path);
    dispatch(app, "project-asked");
}

#[derive(Deserialize)]
pub struct ListedProject {
    id: String,
    name: String,
}

#[derive(Deserialize)]
pub struct ProjectList {
    /// Fichiers, du dernier ouvert au plus ancien : l'identifiant est le chemin.
    recent: Vec<ListedProject>,
    /// Projets gardés par l'application, faute de fichier.
    drafts: Vec<ListedProject>,
    opened: bool,
    /// Le projet ouvert n'a pas de fichier.
    draft: bool,
}

/// Synchrone, donc sur le fil principal : deux mises à jour ne se mélangent pas.
#[tauri::command]
pub fn update_project_menu(app: AppHandle, menu: State<ProjectMenu>, list: ProjectList) -> Result<(), String> {
    let fill = |submenu: &Submenu<Wry>, prefix: &str, projects: &[ListedProject]| -> tauri::Result<()> {
        while submenu.remove_at(0)?.is_some() {}
        for p in projects {
            // « & » souligne la lettre suivante : doublé, il s'affiche.
            submenu.append(&item(&app, &format!("{prefix}{}", p.id), &p.name.replace('&', "&&"), None)?)?;
        }
        submenu.set_enabled(!projects.is_empty())
    };
    let update = || -> tauri::Result<()> {
        fill(&menu.recent, RECENT, &list.recent)?;
        fill(&menu.drafts, DRAFT, &list.drafts)?;
        menu.needs_project.iter().try_for_each(|i| i.set_enabled(list.opened))?;
        menu.delete.set_enabled(list.draft)
    };
    update().map_err(|e| e.to_string())
}
