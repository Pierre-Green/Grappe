//! Les mises à jour, lues dans la dernière release GitHub (`latest.json`, écrit par
//! `scripts/latest-json.mjs`). Rien ne s'installe sans signature valide, ni sans demande.

use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Écouté par `useUpdate.ts` : la part téléchargée, de 0 à 1.
const PROGRESS: &str = "update-progress";
/// Une fenêtre enregistre avant de se fermer.
const CLOSING: Duration = Duration::from_secs(10);

/// La version trouvée, puis son contenu une fois téléchargé.
#[derive(Default)]
pub struct PendingUpdate(Mutex<Option<(Update, Option<Vec<u8>>)>>);

#[derive(Serialize)]
pub struct Release {
    version: String,
    notes: String,
}

/// `None` : l'application est à jour. En développement, il n'y a rien à remplacer.
#[tauri::command]
pub async fn check_update(app: AppHandle, pending: State<'_, PendingUpdate>) -> Result<Option<Release>, String> {
    if tauri::is_dev() {
        return Ok(None);
    }
    let found = app.updater().map_err(|e| e.to_string())?.check().await;
    let found = found.map_err(|e| format!("la recherche de mise à jour a échoué ({e})"))?;
    let release = found.as_ref().map(|u| Release { version: u.version.clone(), notes: u.body.clone().unwrap_or_default() });
    *pending.0.lock().unwrap() = found.map(|u| (u, None));
    Ok(release)
}

/// Télécharge la version trouvée, et vérifie sa signature.
#[tauri::command]
pub async fn download_update(app: AppHandle, pending: State<'_, PendingUpdate>) -> Result<(), String> {
    let Some((update, None)) = pending.0.lock().unwrap().clone() else { return Ok(()) };
    let (mut done, mut told) = (0, 0);
    let progress = |chunk: usize, total: Option<u64>| {
        done += chunk as u64;
        let percent = total.filter(|t| *t > 0).map_or(0, |t| done * 100 / t);
        if percent != told {
            told = percent;
            let _ = app.emit_to("main", PROGRESS, percent as f64 / 100.0);
        }
    };
    let bytes = update.download(progress, || {}).await.map_err(|e| format!("le téléchargement a échoué ({e})"))?;
    *pending.0.lock().unwrap() = Some((update, Some(bytes)));
    Ok(())
}

/// Ferme les autres fenêtres, qui enregistrent, puis installe et relance l'application. La fenêtre
/// principale a déjà enregistré.
#[tauri::command]
pub async fn install_update(app: AppHandle, pending: State<'_, PendingUpdate>) -> Result<(), String> {
    let Some((update, Some(bytes))) = pending.0.lock().unwrap().clone() else {
        return Err("la mise à jour n'est pas téléchargée".into());
    };
    close_others(&app).await?;
    update.install(bytes).map_err(|e| format!("l'installation a échoué ({e})"))?;
    app.restart()
}

async fn close_others(app: &AppHandle) -> Result<(), String> {
    let others = || app.webview_windows().into_values().filter(|w| w.label() != "main");
    others().for_each(|w| drop(w.close()));
    let start = Instant::now();
    while let Some(open) = others().next() {
        if start.elapsed() > CLOSING {
            let title = open.title().unwrap_or_default();
            return Err(format!("la fenêtre « {title} » ne s'est pas fermée : enregistre son contenu, puis recommence"));
        }
        tauri::async_runtime::spawn_blocking(|| std::thread::sleep(Duration::from_millis(50))).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}
