//! Prédiction, autofilter et export des FIR.

use super::waves::WaveCache;
use crate::equipment;
use crate::persistence;
use crate::shapes::ShapeCache;
use crate::speaker_files::BalloonCache;
use grappe_acoustics::{
    autofilter, gains, AutofilterResult, BandSelection, FilterSet, GainProposal, PointResponse, SoundScene,
};
use grappe_core::equipment::Needs;
use grappe_core::prediction::{self, PredictionContext, PredictionResult};
use grappe_core::scene::Scene;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

/// Prête le matériel du projet au calcul acoustique. `waves` : le calcul d'ondes à utiliser.
fn with_prediction_context<T>(
    app: &AppHandle,
    scene: &Scene,
    waves: Option<u64>,
    run: impl FnOnce(&PredictionContext) -> Result<T, String>,
) -> Result<T, String> {
    // Une pièce tout juste ajoutée peut ne pas y être encore.
    let mut own = scene.equipment.clone();
    equipment::complete(app, &mut own, &Needs::of(scene), None)?;
    let settings = persistence::load_settings(app)?;
    let balloons = app.state::<BalloonCache>().load(app, &mut own)?;
    let shapes = app.state::<ShapeCache>().load(app, scene)?;
    run(&PredictionContext {
        clusters: &scene.clusters,
        speakers: &own.speakers,
        bumpers: &own.bumpers,
        bumper_bars: &own.bumper_bars,
        settings: &settings,
        targets: &own.targets,
        cabinets: &own.cabinets,
        balloons: &balloons,
        materials: &own.materials,
        shapes: &shapes,
        waves: app.state::<WaveCache>().get(waves),
    })
}

/// La scène posée, telle que la voit la prédiction.
pub(super) fn with_sound_scene<T>(
    app: &AppHandle,
    scene: &Scene,
    run: impl FnOnce(&SoundScene) -> Result<T, String>,
) -> Result<T, String> {
    with_prediction_context(app, scene, None, |ctx| run(&prediction::resolve(scene, ctx).sound))
}

/// Niveaux sur les surfaces de la scène telle qu'éditée, enregistrée ou non. `waves` : le numéro
/// du calcul d'ondes de cette même scène.
/// Hors du fil principal : le calcul ne doit pas figer la fenêtre.
#[tauri::command(async)]
pub fn compute_prediction(
    app: AppHandle,
    scene: Scene,
    band: BandSelection,
    spacing_m: f64,
    slice_array_id: Option<String>,
    filters: Option<FilterSet>,
    waves: Option<u64>,
) -> Result<PredictionResult, String> {
    with_prediction_context(&app, &scene, waves, |ctx| {
        prediction::predict(
            &scene, band, spacing_m, slice_array_id.as_deref(), filters.as_ref(), ctx,
        )
    })
}

/// Réponse en fréquence en un point `[x, y, z]` de la scène, m.
#[tauri::command(async)]
pub fn compute_point_response(
    app: AppHandle,
    scene: Scene,
    point: [f64; 3],
    surface_id: Option<String>,
    filters: Option<FilterSet>,
    waves: Option<u64>,
) -> Result<PointResponse, String> {
    with_prediction_context(&app, &scene, waves, |ctx| {
        let sound = prediction::resolve(&scene, ctx).sound;
        grappe_acoustics::point_response(&sound, point.into(), surface_id.as_deref(), filters.as_ref())
    })
}

/// Filtre de chaque boîte pour la scène telle qu'éditée, et bilan des plafonds.
#[tauri::command(async)]
pub fn compute_autofilter(app: AppHandle, scene: Scene) -> Result<AutofilterResult, String> {
    with_sound_scene(&app, &scene, autofilter::compute)
}

/// Gain qui amène chaque source à la cible dans sa zone.
#[tauri::command(async)]
pub fn compute_gain_proposals(app: AppHandle, scene: Scene) -> Result<Vec<GainProposal>, String> {
    with_sound_scene(&app, &scene, gains::propose)
}

/// Écrit les FIR dans un nouveau sous-dossier de celui que l'utilisateur
/// choisit : rien d'existant n'est écrasé. Renvoie son chemin, `None` si annulé.
#[tauri::command]
pub async fn export_filters(
    app: AppHandle,
    scene: Scene,
    filters: FilterSet,
) -> Result<Option<String>, String> {
    let files = with_sound_scene(&app, &scene, |sound| autofilter::export(sound, &filters))?;
    let Some(parent) =
        app.dialog().file().set_title("Dossier où écrire les FIR").blocking_pick_folder()
    else {
        return Ok(None);
    };
    let parent = parent.into_path().map_err(|e| e.to_string())?;
    let base = format!("FIR_{}_{}k", autofilter::file_name(&scene.name), scene.autofilter.sample_rate_hz / 1000.0);
    let folder = (1..)
        .map(|i| parent.join(if i == 1 { base.clone() } else { format!("{base}_{i}") }))
        .find(|p| !p.exists())
        .expect("suite infinie");
    let failed = |e: std::io::Error| format!("écriture impossible : {e}");
    // Écrits à côté : le dossier ne prend son nom qu'une fois complet.
    let partial = folder.with_file_name(format!("{}.partiel-{}", folder.file_name().expect("nommé juste avant").to_string_lossy(), std::process::id()));
    std::fs::create_dir(&partial).map_err(failed)?;
    let written = files.into_iter().try_for_each(|(name, content)| std::fs::write(partial.join(name), content)).and_then(|()| std::fs::rename(&partial, &folder));
    if let Err(e) = written {
        // Ce dossier vient d'être créé ici : il ne contient que ces fichiers.
        let _ = std::fs::remove_dir_all(&partial);
        return Err(failed(e));
    }
    Ok(Some(folder.to_string_lossy().into_owned()))
}
