//! L'éditeur d'enceinte : son dossier et ses mesures.

use crate::speaker_files::{self as files, MESH_EXTENSIONS};
use grappe_loudspeaker::directivity::{directivity, Directivity};
use grappe_loudspeaker::import::{read_batch, Arrangement, Batch, Column, FileError, Placement};
use grappe_loudspeaker::response::Response;
use grappe_core::cabinet::CabinetModel;
use grappe_core::view::{Subject, SpeakerView};
use grappe_core::speaker::SpeakerModel;
use grappe_loudspeaker::set::Set;
use grappe_loudspeaker::{AxisCurve, BalloonFile, Level, MeasurementSet, Mesh, MicAngles, SpeakerData, Symmetry};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

#[tauri::command(async)]
pub fn load_speaker_data(app: AppHandle, speaker_id: String) -> Result<SpeakerData, String> {
    files::load(&app, &speaker_id)
}

#[tauri::command(async)]
pub fn save_speaker_data(app: AppHandle, data: SpeakerData) -> Result<(), String> {
    files::save(&app, &data)?;
    // Les relevés changent la prédiction, affichée dans l'autre fenêtre.
    app.emit("speaker-data-saved", &data.speaker_id).map_err(|e| e.to_string())
}

/// La géométrie du dossier et de la fiche tels qu'édités, avant tout enregistrement.
#[tauri::command(async)]
pub fn describe_speaker(
    data: SpeakerData,
    speaker: Option<SpeakerModel>,
    cabinet: Option<CabinetModel>,
) -> Result<SpeakerView, String> {
    data.check()?;
    match (speaker, cabinet) {
        (Some(s), _) => s.check().map(|()| Subject::Speaker(&s).view(&data)),
        (None, Some(c)) => c.check().map(|()| Subject::Cabinet(&c).view(&data)),
        (None, None) => Err("il manque la fiche".into()),
    }
}

/// Demande un modèle 3D et le copie dans le dossier. `None` si annulé.
#[tauri::command]
pub async fn import_speaker_mesh(app: AppHandle, speaker_id: String) -> Result<Option<String>, String> {
    let dialog = app.dialog().file().set_title("Choisir le modèle 3D");
    let Some(file) = dialog.add_filter("Modèle 3D", &MESH_EXTENSIONS).blocking_pick_file() else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    files::add_mesh(&app, &speaker_id, &path).map(Some)
}

/// Demande un `.grain` à ballons, le vérifie et le copie dans le dossier. `None` si annulé.
#[tauri::command]
pub async fn import_speaker_balloons(app: AppHandle, speaker_id: String) -> Result<Option<BalloonFile>, String> {
    let dialog = app.dialog().file().set_title("Choisir les ballons").add_filter("Ballons Grain", &["grain"]);
    let Some(file) = dialog.blocking_pick_file() else { return Ok(None) };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let read = tauri::async_runtime::spawn_blocking(move || files::add_balloons(&app, &speaker_id, &path));
    read.await.map_err(|e| e.to_string())?.map(Some)
}

/// Fabrique le ballon de l'enceinte telle qu'éditée, et range son fichier dans le dossier.
#[tauri::command(async)]
pub fn make_speaker_balloon(
    app: AppHandle,
    data: SpeakerData,
    speaker: Option<SpeakerModel>,
    cabinet: Option<CabinetModel>,
) -> Result<BalloonFile, String> {
    files::make_balloon(&app, &edited(&data, &speaker, &cabinet)?, &data)
}

/// L'enceinte telle qu'éditée, si sa fiche et son dossier vont ensemble.
fn edited<'a>(data: &SpeakerData, speaker: &'a Option<SpeakerModel>, cabinet: &'a Option<CabinetModel>) -> Result<Subject<'a>, String> {
    data.check()?;
    let subject = match (speaker, cabinet) {
        (Some(s), _) => Subject::Speaker(s),
        (None, Some(c)) => Subject::Cabinet(c),
        (None, None) => return Err("il manque la fiche".into()),
    };
    if subject.id() != data.speaker_id {
        return Err("la fiche et le dossier ne décrivent pas la même enceinte".into());
    }
    Ok(subject)
}

#[derive(Serialize)]
struct Radiation {
    #[serde(flatten)]
    shape: Directivity,
    /// Ce qui est mesuré, et ce qui est supposé.
    notes: Vec<String>,
}

/// Le ballon que lit la prédiction, vu à cette distance : sa forme et tous ses niveaux.
/// En binaire : la taille de la forme (u32), la forme en JSON complétée d'espaces jusqu'à un
/// multiple de 4, puis les niveaux (`Levels::to_bytes`).
#[tauri::command(async)]
pub fn compute_speaker_radiation(
    app: AppHandle,
    shown: State<files::ShownBalloons>,
    data: SpeakerData,
    speaker: Option<SpeakerModel>,
    cabinet: Option<CabinetModel>,
    distance_m: f64,
    per_octave: usize,
) -> Result<tauri::ipc::Response, String> {
    let subject = edited(&data, &speaker, &cabinet)?;
    let balloons = shown.load(&app, &subject, &data)?;
    let (mics, levels) = subject.radiation(&balloons, distance_m)?;
    let levels = levels.simplified(per_octave)?;
    let notes = balloons.imported.iter().chain([&balloons.made]).flat_map(|b| b.notes().to_vec()).collect();
    let shape = Radiation { shape: directivity(mics, &levels, Symmetry::None), notes };
    let mut shape = serde_json::to_vec(&shape).map_err(|e| e.to_string())?;
    shape.resize(shape.len().next_multiple_of(4), b' ');
    let mut out = (shape.len() as u32).to_le_bytes().to_vec();
    out.extend(shape);
    out.extend(levels.to_bytes());
    Ok(tauri::ipc::Response::new(out))
}

/// Les enceintes dont on peut reprendre le modèle 3D : identifiant et nom.
#[tauri::command(async)]
pub fn list_speaker_meshes(app: AppHandle, speaker_id: String) -> Result<Vec<(String, String)>, String> {
    files::with_mesh(&app, &speaker_id)
}

#[tauri::command(async)]
pub fn copy_speaker_mesh(app: AppHandle, speaker_id: String, from: String) -> Result<Mesh, String> {
    files::copy_mesh(&app, &speaker_id, &from)
}

/// En binaire : un modèle pèse plusieurs mégaoctets.
#[tauri::command(async)]
pub fn read_speaker_mesh(app: AppHandle, speaker_id: String, file: String) -> Result<tauri::ipc::Response, String> {
    files::read_mesh(&app, &speaker_id, &file).map(tauri::ipc::Response::new)
}

/// Les fichiers lus, en attendant qu'on confirme les angles. Ils restent ici :
/// un relevé complet fait des centaines de mégaoctets.
#[derive(Default)]
pub struct PendingImport(Mutex<Option<(String, Batch)>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    curves: usize,
    first_name: String,
    /// Une par courbe, avec la position que suggère son nom. Vide au-delà de
    /// `BY_HAND` : personne ne les placera une à une.
    guessed: Vec<Guessed>,
    columns: Vec<Column>,
    placement: Placement,
    band_hz: [f64; 2],
    has_phase: bool,
    relative: bool,
    errors: Vec<FileError>,
    source: String,
}

/// Courbes qu'on accepte de placer à la main.
const BY_HAND: usize = 200;

#[derive(Serialize)]
struct Guessed {
    name: String,
    mic: MicAngles,
    /// Lue dans le nom.
    found: bool,
}

/// Demande des fichiers, ou un dossier entier, et les lit sans rien enregistrer.
/// `None` si annulé.
#[tauri::command]
pub async fn pick_measurements(
    app: AppHandle,
    pending: State<'_, PendingImport>,
    speaker_id: String,
    folder: bool,
) -> Result<Option<ImportPreview>, String> {
    const EXTENSIONS: [&str; 4] = ["txt", "frd", "csv", "dat"];
    let dialog = app.dialog().file().set_title("Choisir les mesures");
    let path = |f: FilePath| f.into_path().map_err(|e| e.to_string());
    let (paths, source) = if folder {
        let Some(chosen) = dialog.blocking_pick_folder() else { return Ok(None) };
        let chosen = path(chosen)?;
        let entries = std::fs::read_dir(&chosen).map_err(|e| format!("{} : {e}", chosen.display()))?;
        let known = |p: &std::path::PathBuf| {
            let extension = p.extension().map(|e| e.to_string_lossy().to_lowercase());
            extension.is_some_and(|e| EXTENSIONS.contains(&e.as_str()))
        };
        let mut files: Vec<_> = entries.filter_map(|e| Some(e.ok()?.path())).filter(known).collect();
        files.sort();
        (files, chosen.file_name().unwrap_or_default().to_string_lossy().into_owned())
    } else {
        let Some(chosen) = dialog.add_filter("Mesures", &EXTENSIONS).blocking_pick_files() else { return Ok(None) };
        let files = chosen.into_iter().map(path).collect::<Result<Vec<_>, _>>()?;
        let first = files.first().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy().into_owned();
        (files, first)
    };
    if paths.is_empty() {
        return Err("aucun fichier de mesure (txt, frd, csv, dat) dans ce dossier".into());
    }
    let names: Vec<String> =
        paths.iter().map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
    let batch = read_batch(&names, |i| std::fs::read(&paths[i]).map_err(|e| e.to_string()))?;
    let guess = batch.guess();
    let guessed = if batch.names.len() <= BY_HAND {
        let front = MicAngles { horizontal_deg: 0.0, vertical_deg: 0.0, distance_m: batch.distance_m.unwrap_or(1.0) };
        let place = |(name, mic): (&String, Option<MicAngles>)| {
            Guessed { name: name.clone(), mic: mic.unwrap_or(front), found: mic.is_some() }
        };
        batch.names.iter().zip(batch.suggested()).map(place).collect()
    } else {
        Vec::new()
    };
    let preview = ImportPreview {
        guessed,
        curves: batch.names.len(),
        first_name: batch.names[0].clone(),
        columns: batch.columns.clone(),
        placement: guess,
        band_hz: batch.band_hz(),
        has_phase: batch.has_phase(),
        relative: batch.relative,
        errors: batch.errors.clone(),
        source,
    };
    *pending.0.lock().map_err(|e| e.to_string())? = Some((speaker_id, batch));
    Ok(Some(preview))
}

const NOTHING_PENDING: &str = "cet import n'est plus en attente : choisis à nouveau les fichiers";

/// Ce que donneraient ces angles.
#[tauri::command(async)]
pub fn arrange_measurements(
    pending: State<'_, PendingImport>,
    speaker_id: String,
    placement: Placement,
) -> Result<Arrangement, String> {
    match &*pending.0.lock().map_err(|e| e.to_string())? {
        Some((id, batch)) if *id == speaker_id => batch.arrange(&placement),
        _ => Err(NOTHING_PENDING.into()),
    }
}

#[tauri::command(async)]
pub fn cancel_measurements(pending: State<'_, PendingImport>, speaker_id: String) -> Result<(), String> {
    let mut pending = pending.0.lock().map_err(|e| e.to_string())?;
    if pending.as_ref().is_some_and(|(id, _)| *id == speaker_id) {
        *pending = None;
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSet {
    #[serde(flatten)]
    fields: SetFields,
    placement: Placement,
}

/// Ce que l'utilisateur dit d'un relevé, importé ou mesuré.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetFields {
    /// Choisi par l'interface, comme pour les autres objets.
    pub id: String,
    name: String,
    origin_id: String,
    way: String,
    level: Level,
    symmetry: Symmetry,
    prediction_hz: Option<[f64; 2]>,
    far_field: bool,
    source: String,
    /// Le ballon fabriqué reprend aussi la réponse dans l'axe.
    #[serde(default)]
    axis: bool,
}

impl SetFields {
    /// Écrit le relevé et rend la ligne à ajouter au dossier.
    pub fn save(self, app: &AppHandle, speaker_id: &str, set: &Set, band_hz: [f64; 2], simulated: bool) -> Result<MeasurementSet, String> {
        files::save_set(app, speaker_id, &self.id, set)?;
        let axis = if self.axis { files::open_set(app, speaker_id, &self.id)?.axis()? } else { None };
        Ok(MeasurementSet {
            axis,
            simulated,
            id: self.id,
            name: self.name,
            origin_id: self.origin_id,
            level: self.level,
            way: self.way,
            symmetry: self.symmetry,
            prediction_hz: self.prediction_hz,
            far_field: self.far_field,
            source: self.source,
            positions: set.mics.len(),
            band_hz,
            has_phase: set.has_phase,
        })
    }
}

/// Écrit le relevé et rend la ligne à ajouter au dossier.
#[tauri::command(async)]
pub fn import_measurements(
    app: AppHandle,
    pending: State<'_, PendingImport>,
    speaker_id: String,
    set: NewSet,
) -> Result<MeasurementSet, String> {
    let mut pending = pending.0.lock().map_err(|e| e.to_string())?;
    // Refusé ou pas écrit, l'import reste en attente : on corrige et on recommence.
    let batch = match &mut *pending {
        Some((id, batch)) if *id == speaker_id => batch,
        _ => return Err(NOTHING_PENDING.into()),
    };
    batch.arrange(&set.placement)?;
    let band_hz = batch.band_hz();
    let saved = batch.lend_set(&set.placement, |data| set.fields.save(&app, &speaker_id, data, band_hz, false))?;
    *pending = None;
    Ok(saved)
}

/// La réponse dans l'axe d'un relevé, à garder dans le dossier. `None` : rien dans l'axe.
#[tauri::command(async)]
pub fn read_axis(app: AppHandle, speaker_id: String, set_id: String) -> Result<Option<AxisCurve>, String> {
    files::open_set(&app, &speaker_id, &set_id)?.axis()
}

/// Forme du ballon et coupes, pour des bandes de cette finesse.
#[tauri::command(async)]
pub fn compute_directivity(
    app: AppHandle,
    speaker_id: String,
    set_id: String,
    symmetry: Symmetry,
    per_octave: usize,
) -> Result<Directivity, String> {
    let mut set = files::open_set(&app, &speaker_id, &set_id)?;
    let levels = set.levels()?.simplified(per_octave)?;
    Ok(directivity(set.mics()?, &levels, symmetry))
}

/// Tous les niveaux d'un relevé, en binaire (`Levels::to_bytes`) : l'interface
/// change ensuite de fréquence sans rien redemander.
#[tauri::command(async)]
pub fn read_levels(
    app: AppHandle,
    speaker_id: String,
    set_id: String,
    per_octave: usize,
) -> Result<tauri::ipc::Response, String> {
    let levels = files::open_set(&app, &speaker_id, &set_id)?.levels()?.simplified(per_octave)?;
    Ok(tauri::ipc::Response::new(levels.to_bytes()))
}

/// La courbe d'une position. `None` : prévue mais pas mesurée.
#[tauri::command(async)]
pub fn read_response(
    app: AppHandle,
    speaker_id: String,
    set_id: String,
    position: usize,
    remove_delay: bool,
) -> Result<Option<Response>, String> {
    files::open_set(&app, &speaker_id, &set_id)?.response(position, remove_delay)
}
