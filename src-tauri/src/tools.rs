//! Les fenêtres du menu Outils, une seule de chaque.

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

/// Suit le projet de la fenêtre principale : elle se ferme avec elle.
pub const LOADS: &str = "loads";
pub const WST: &str = "wst";
pub const LIBRARY: &str = "library";

/// Écouté par `LibraryWindow.vue`.
const SHOW: &str = "library-show";

pub fn open(app: &AppHandle, tool: &'static str) {
    spawn(app, tool, None);
}

/// `part` : ce que montre la bibliothèque (`parts`, `targets`, `materials`, `sounds`), `online` pour ce
/// qui se télécharge, `import` pour choisir un fichier de pièces, `asked` pour celui que le système vient de donner.
pub fn show_library(app: &AppHandle, part: &str) {
    spawn(app, LIBRARY, Some(part.to_string()));
}

#[tauri::command]
pub fn open_library(app: AppHandle, part: String) -> Result<(), String> {
    if !["parts", "online", "targets", "materials", "sounds"].contains(&part.as_str()) {
        return Err(format!("« {part} » n'est pas dans la bibliothèque"));
    }
    show_library(&app, &part);
    Ok(())
}

/// Une création de fenêtre bloque sous Windows depuis le fil principal, où arrivent les menus.
fn spawn(app: &AppHandle, tool: &'static str, part: Option<String>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = show(&app, tool, part.as_deref()) {
            eprintln!("fenêtre {tool} : {e}");
        }
    });
}

/// La rouvrir la ramène devant.
fn show(app: &AppHandle, tool: &str, part: Option<&str>) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(tool) {
        window.unminimize()?;
        window.set_focus()?;
        return part.map_or(Ok(()), |p| window.emit_to(tool, SHOW, p));
    }
    let (title, width, height) = match tool {
        LOADS => ("Charges dimensionnantes", 1200.0, 800.0),
        LIBRARY => ("Bibliothèque", 1240.0, 800.0),
        _ => ("Calculette WST", 1300.0, 860.0),
    };
    let page = part.map_or(tool.to_string(), |p| format!("{tool}/{p}"));
    WebviewWindowBuilder::new(app, tool, WebviewUrl::App(format!("index.html#/{page}").into()))
        .title(title)
        .inner_size(width, height)
        .min_inner_size(720.0, 480.0)
        .build()
        .map(|_| ())
}

pub fn close(app: &AppHandle, tool: &str) {
    if let Some(window) = app.get_webview_window(tool) {
        let _ = window.close();
    }
}
