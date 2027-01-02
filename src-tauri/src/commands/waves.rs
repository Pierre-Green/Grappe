//! Le calcul d'ondes du grave. Long de quelques secondes, il se lance à part ; la carte et la
//! réponse s'en servent ensuite par son numéro.

use super::acoustics::with_sound_scene;
use grappe_acoustics::waves::{self, Engine, Waves};
use grappe_acoustics::FilterSet;
use grappe_core::scene::Scene;
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};

#[derive(Default)]
pub struct WaveCache {
    /// Le dernier calcul demandé : les précédents s'arrêtent.
    asked: AtomicU64,
    last: Mutex<Option<(u64, Arc<Waves>)>>,
    /// Un seul à la fois : deux se partageraient la carte graphique et sa mémoire.
    running: Mutex<()>,
}

impl WaveCache {
    pub fn get(&self, id: Option<u64>) -> Option<Arc<Waves>> {
        let last = self.last.lock().ok()?;
        last.as_ref().filter(|(known, _)| Some(*known) == id).map(|(_, w)| w.clone())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WavesView {
    id: u64,
    engine: String,
    top_hz: f64,
    took_s: f64,
    cut_short: bool,
}

/// `None` : un autre calcul a été demandé entre-temps, ou celui-ci annulé.
#[tauri::command(async)]
pub fn compute_waves(app: AppHandle, scene: Scene, slice_array_id: Option<String>, filters: Option<FilterSet>) -> Result<Option<WavesView>, String> {
    let cache = app.state::<WaveCache>();
    let id = cache.asked.fetch_add(1, Ordering::SeqCst) + 1;
    let goes_on = || cache.asked.load(Ordering::SeqCst) == id;
    let _alone = cache.running.lock().map_err(|e| e.to_string())?;
    if !goes_on() {
        return Ok(None);
    }
    let start = std::time::Instant::now();
    let mics: Vec<_> = scene.mics.iter().map(|m| [m.x, m.y, m.z].into()).collect();
    let found = with_sound_scene(&app, &scene, |sound| waves::compute(sound, &mics, slice_array_id.as_deref(), filters.as_ref(), Engine::Auto, &goes_on));
    let found = match found {
        Err(e) if e == waves::CANCELLED => return Ok(None),
        found => found?,
    };
    let view = WavesView {
        id,
        engine: found.engine.clone(),
        top_hz: found.lines_hz().iter().copied().fold(0.0, f64::max),
        took_s: start.elapsed().as_secs_f64(),
        cut_short: found.cut_short,
    };
    *cache.last.lock().map_err(|e| e.to_string())? = Some((id, Arc::new(found)));
    Ok(Some(view))
}

/// Arrête le calcul en cours et libère le dernier.
#[tauri::command]
pub fn cancel_waves(app: AppHandle) {
    let cache = app.state::<WaveCache>();
    cache.asked.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut last) = cache.last.lock() {
        *last = None;
    };
}
