//! L'assistant de mesure : une prise ouverte à la fois, et le fil qui la fait.

use super::loudspeaker::SetFields;
use crate::audio::{self, AudioDevice, Wiring};
use crate::speaker_files as files;
use grappe_loudspeaker::directivity::{directivity, Directivity};
use grappe_loudspeaker::response::{simplify, Response};
use grappe_loudspeaker::set::{Levels, Meter};
use grappe_loudspeaker::{check_id, MeasurementSet, Mic, MicAngles, Symmetry};
use grappe_measure::bench::{simulated_take, travel_s, Positioner, SimulatedBench};
use grappe_measure::impulse::{Impulse, Quality, Window, KEPT_S};
use grappe_measure::plan::Plan;
use grappe_measure::store::{Capture, Mode, Store};
use grappe_measure::sweep::{Deconvolver, Sweep};
use grappe_measure::SPEED_OF_SOUND;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

/// Retard admis entre l'ordre de jouer et le son, s.
const LATENCY_S: f64 = 0.35;
/// Niveau que donne un calibreur de micro, dB SPL.
const CALIBRATOR_DB: f64 = 94.0;
/// Points d'une réponse impulsionnelle dessinée.
const DRAWN: usize = 1200;

#[derive(Default)]
pub struct Bench {
    open: Mutex<Option<Session>>,
    running: AtomicBool,
    stop: AtomicBool,
}

struct Session {
    speaker_id: String,
    store: Store,
    window: Window,
    levels: Levels,
}

impl Session {
    fn new(speaker_id: String, store: Store, window_s: f64) -> Result<Self, String> {
        let window = store.window(window_s)?;
        let levels = store.levels(&window)?;
        Ok(Self { speaker_id, store, window, levels })
    }
}

type Open<'a> = MutexGuard<'a, Option<Session>>;

impl Bench {
    fn lock(&self) -> Result<Open<'_>, String> {
        self.open.lock().map_err(|e| e.to_string())
    }

    fn idle(&self) -> Result<(), String> {
        if self.running.load(Ordering::Acquire) { Err("une mesure est en cours".into()) } else { Ok(()) }
    }

    /// Prend la carte son, ou dit qu'elle sert déjà.
    fn reserve(&self) -> Result<Reserved<'_>, String> {
        if self.running.swap(true, Ordering::AcqRel) { Err("une mesure est en cours".into()) } else { Ok(Reserved(self)) }
    }
}

/// La carte son, rendue à la fin quoi qu'il arrive.
struct Reserved<'a>(&'a Bench);

impl Drop for Reserved<'_> {
    fn drop(&mut self) {
        self.0.running.store(false, Ordering::Release);
    }
}

/// La prise ouverte, si c'est bien celle qu'on croit : une autre fenêtre a pu
/// ouvrir la sienne.
fn session<'a>(open: &'a mut Open<'_>, id: &str) -> Result<&'a mut Session, String> {
    open.as_mut()
        .filter(|s| s.store.capture.id == id)
        .ok_or_else(|| "cette prise n'est plus ouverte : reprends-la depuis la liste".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureState {
    id: String,
    mode: Mode,
    origin_id: String,
    simulated: bool,
    sample_rate_hz: f64,
    sweep: Sweep,
    positions: Vec<MicAngles>,
    done: Vec<bool>,
    band_hz: [f64; 2],
    /// Toutes les prises faites sont étalonnées.
    calibrated: bool,
}

fn state(s: &Session) -> Result<CaptureState, String> {
    let c = &s.store.capture;
    let hz = s.window.frequencies_hz();
    Ok(CaptureState {
        id: c.id.clone(),
        mode: c.mode,
        origin_id: c.origin_id.clone(),
        simulated: c.simulated,
        sample_rate_hz: c.sample_rate_hz,
        sweep: c.sweep,
        positions: c.mics.iter().map(Mic::angles).collect(),
        done: s.store.done.clone(),
        band_hz: [hz[0].into(), hz[hz.len() - 1].into()],
        calibrated: s.store.done.contains(&true) && s.store.all(|t| t.spl_offset_db.is_some())?,
    })
}

#[tauri::command(async)]
pub fn list_audio_devices() -> Result<Vec<AudioDevice>, String> {
    audio::devices()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanView {
    positions: Vec<MicAngles>,
    /// Déplacements seuls, au banc supposé.
    travel_s: f64,
}

#[tauri::command(async)]
pub fn plan_capture(plan: Plan) -> Result<PlanView, String> {
    let mics = plan.mics()?;
    Ok(PlanView { positions: mics.iter().map(Mic::angles).collect(), travel_s: travel_s(&mics) })
}

#[derive(Deserialize)]
pub struct Placed {
    mic: MicAngles,
    /// Son rang dans la liste d'avant, s'il y était.
    from: Option<usize>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Positions {
    List { list: Vec<Placed> },
    Plan { plan: Plan },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewCapture {
    id: String,
    origin_id: String,
    simulated: bool,
    sample_rate_hz: f64,
    sweep: Sweep,
    window_s: f64,
    positions: Positions,
}

/// Ouvre une prise, ou change les positions de celle qui l'est déjà.
#[tauri::command(async)]
pub fn prepare_capture(app: AppHandle, bench: State<Bench>, speaker_id: String, capture: NewCapture) -> Result<CaptureState, String> {
    bench.idle()?;
    check_id(&capture.id)?;
    let (mode, placed) = match capture.positions {
        Positions::Plan { plan } => (Mode::Bench, plan.mics()?.into_iter().map(|m| (m, None)).collect::<Vec<_>>()),
        Positions::List { list } => {
            (Mode::Points, list.iter().map(|p| (Mic::from_angles(&p.mic), p.from)).collect())
        }
    };
    let mut open = bench.lock()?;
    let folder = files::capture_dir(&app, &speaker_id, &capture.id)?;
    if open.as_ref().is_none_or(|s| s.speaker_id != speaker_id || s.store.capture.id != capture.id) {
        // Une autre fenêtre a pris sa place, ou elle vient d'être reprise.
        if let Ok(store) = Store::open(&folder) {
            *open = Some(Session::new(speaker_id.clone(), store, capture.window_s)?);
        }
    }
    if let Some(s) = open.as_mut().filter(|s| s.speaker_id == speaker_id && s.store.capture.id == capture.id) {
        let now = &mut s.store.capture;
        let started = s.store.done.contains(&true);
        let same = now.sample_rate_hz == capture.sample_rate_hz
            && [now.sweep.from_hz, now.sweep.to_hz] == [capture.sweep.from_hz, capture.sweep.to_hz]
            && now.simulated == capture.simulated;
        if started && !same {
            return Err("la bande et la carte son ne changent plus une fois la prise commencée".into());
        }
        if same {
            capture.sweep.check(capture.sample_rate_hz)?;
            (now.sweep, now.origin_id) = (capture.sweep, capture.origin_id);
            s.store.arrange(&placed)?;
            let window = s.store.window(capture.window_s)?;
            (s.levels, s.window) = (s.store.levels(&window)?, window);
            return state(s);
        }
    }
    let store = Store::create(&folder, Capture {
        format_version: 1,
        id: capture.id,
        mode,
        origin_id: capture.origin_id,
        simulated: capture.simulated,
        sample_rate_hz: capture.sample_rate_hz,
        sweep: capture.sweep,
        mics: placed.iter().map(|p| p.0).collect(),
    })?;
    let session = Session::new(speaker_id, store, capture.window_s)?;
    let view = state(&session);
    *open = Some(session);
    view
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSummary {
    id: String,
    mode: Mode,
    simulated: bool,
    positions: usize,
    done: usize,
    /// Dernière écriture, ms depuis 1970.
    changed_ms: u64,
    bytes: u64,
}

/// Les prises gardées, la plus récente d'abord. Une prise vide n'en est pas une.
#[tauri::command(async)]
pub fn list_captures(app: AppHandle, speaker_id: String) -> Result<Vec<CaptureSummary>, String> {
    let root = files::captures_dir(&app, &speaker_id)?;
    let Ok(entries) = std::fs::read_dir(&root) else { return Ok(Vec::new()) };
    let read = |entry: std::fs::DirEntry| {
        let store = Store::open(&entry.path()).ok()?;
        let file = std::fs::metadata(entry.path().join("impulses.f32")).ok()?;
        let changed = file.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
        let done = store.done.iter().filter(|d| **d).count();
        Some(CaptureSummary {
            // Le nom du dossier fait foi : c'est lui qu'on rouvre.
            id: entry.file_name().into_string().ok()?,
            mode: store.capture.mode,
            simulated: store.capture.simulated,
            positions: store.done.len(),
            done,
            changed_ms: changed.as_millis() as u64,
            // Le fichier est troué : seules les positions faites occupent le disque.
            bytes: file.len() / store.done.len() as u64 * done as u64,
        })
    };
    let mut all: Vec<_> = entries.filter_map(|e| read(e.ok()?)).filter(|c| c.done > 0).collect();
    all.sort_by_key(|c| std::cmp::Reverse(c.changed_ms));
    Ok(all)
}

#[tauri::command(async)]
pub fn open_capture(app: AppHandle, bench: State<Bench>, speaker_id: String, id: String, window_s: f64) -> Result<CaptureState, String> {
    bench.idle()?;
    let store = Store::open(&files::capture_dir(&app, &speaker_id, &id)?)?;
    let session = Session::new(speaker_id, store, window_s)?;
    let view = state(&session);
    *bench.lock()? = Some(session);
    view
}

#[tauri::command(async)]
pub fn delete_capture(app: AppHandle, bench: State<Bench>, speaker_id: String, id: String) -> Result<(), String> {
    bench.idle()?;
    let folder = files::capture_dir(&app, &speaker_id, &id)?;
    let mut open = bench.lock()?;
    if open.as_ref().is_some_and(|s| s.speaker_id == speaker_id && s.store.capture.id == id) {
        *open = None;
    }
    std::fs::remove_dir_all(&folder).map_err(|e| format!("{} : {e}", folder.display()))
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    id: String,
    /// À faire, dans cet ordre.
    positions: Vec<usize>,
    /// `None` : enceinte simulée.
    wiring: Option<Wiring>,
    /// dB SPL d'un signal pleine échelle au micro.
    spl_at_full_scale_db: Option<f64>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    id: String,
    /// Celle qui vient d'être faite.
    position: Option<usize>,
    /// Celle qui commence.
    next: Option<usize>,
    running: bool,
    error: Option<String>,
}

/// Lance la série et rend la main ; la suite arrive par l'événement « capture ».
#[tauri::command(async)]
pub fn run_capture(window: WebviewWindow, bench: State<Bench>, run: Run) -> Result<(), String> {
    let capture = {
        let mut open = bench.lock()?;
        let s = session(&mut open, &run.id)?;
        if run.positions.is_empty() || run.positions.iter().any(|p| *p >= s.store.done.len()) {
            return Err("aucune position à mesurer".into());
        }
        s.store.capture.clone()
    };
    if capture.simulated != run.wiring.is_none() {
        return Err("cette prise mélangerait vraies mesures et simulation".into());
    }
    if capture.mode == Mode::Bench && !capture.simulated {
        return Err("aucun banc motorisé n'est encore pris en charge".into());
    }
    // Rendue par le fil de la série, qui survit à cette fonction.
    std::mem::forget(bench.reserve()?);
    bench.stop.store(false, Ordering::Release);
    std::thread::spawn(move || {
        let app = window.app_handle().clone();
        let bench = app.state::<Bench>();
        let tell = |position, next, running, error| {
            let _ = window.emit_to(window.label(), "capture", Progress { id: run.id.clone(), position, next, running, error });
        };
        let reserved = Reserved(&bench);
        let result = series(&bench, &capture, &run, &window, &tell);
        drop(reserved);
        tell(None, None, false, result.err());
    });
    Ok(())
}

fn series(
    bench: &Bench,
    capture: &Capture,
    run: &Run,
    window: &WebviewWindow,
    tell: &dyn Fn(Option<usize>, Option<usize>, bool, Option<String>),
) -> Result<(), String> {
    let rate = capture.sample_rate_hz;
    let signal = capture.sweep.samples(rate);
    let furthest = run.positions.iter().map(|p| capture.mics[*p].distance_m).fold(0.0, f64::max);
    let tail = ((LATENCY_S + KEPT_S + furthest / SPEED_OF_SOUND) * rate) as usize;
    let frames = signal.len() + tail;
    let mut deconvolver = Deconvolver::new(&signal, frames);
    let mut motors = (capture.mode == Mode::Bench).then(SimulatedBench::default);
    let mut before = None;
    for &position in &run.positions {
        // Fenêtre fermée : plus personne ne peut arrêter la série.
        if bench.stop.load(Ordering::Acquire) || window.app_handle().get_webview_window(window.label()).is_none() {
            break;
        }
        tell(before.take(), Some(position), true, None);
        let mic = &capture.mics[position];
        if let Some(motors) = &mut motors {
            motors.move_to(&mic.angles())?;
        }
        let (heard, reference) = match &run.wiring {
            None => {
                let [heard, reference] = simulated_take(&signal, frames, rate, mic);
                (heard, Some(reference))
            }
            Some(wiring) => {
                let take = audio::record(wiring, rate as u32, &signal, frames)?;
                (take.mic, take.reference)
            }
        };
        let response = deconvolver.response(&heard, reference.as_deref());
        let mut take = Impulse::cut(&response, tail, rate, mic.distance_m, reference.is_some());
        let peak = heard.iter().fold(0f32, |a, v| a.max(v.abs()));
        take.recorded_dbfs = 20.0 * f64::from(peak).max(1e-9).log10();
        take.spl_offset_db = run.spl_at_full_scale_db.map(|db| db + capture.sweep.level_dbfs);
        let mut open = bench.lock()?;
        let s = session(&mut open, &run.id)?;
        s.store.put(position, &take)?;
        let spectrum = s.window.spectrum(&mut Default::default(), &take, mic.distance_m);
        s.levels.put(&Meter::new(&s.window.frequencies_hz()), position, &spectrum);
        before = Some(position);
    }
    if before.is_some() {
        tell(before, None, true, None);
    }
    Ok(())
}

/// S'arrête après la position en cours.
#[tauri::command]
pub fn stop_capture(bench: State<Bench>) {
    bench.stop.store(true, Ordering::Release);
}

/// Refait tous les spectres avec une autre fenêtre.
#[tauri::command(async)]
pub fn set_capture_window(bench: State<Bench>, id: String, window_s: f64) -> Result<CaptureState, String> {
    bench.idle()?;
    let mut open = bench.lock()?;
    let s = session(&mut open, &id)?;
    let window = s.store.window(window_s)?;
    (s.levels, s.window) = (s.store.levels(&window)?, window);
    state(s)
}

#[tauri::command(async)]
pub fn compute_capture_directivity(bench: State<Bench>, id: String, symmetry: Symmetry, per_octave: usize) -> Result<Directivity, String> {
    let mut open = bench.lock()?;
    let s = session(&mut open, &id)?;
    Ok(directivity(s.store.capture.mics.clone(), &s.levels.simplified(per_octave)?, symmetry))
}

#[tauri::command(async)]
pub fn read_capture_levels(bench: State<Bench>, id: String, per_octave: usize) -> Result<tauri::ipc::Response, String> {
    let mut open = bench.lock()?;
    Ok(tauri::ipc::Response::new(session(&mut open, &id)?.levels.simplified(per_octave)?.to_bytes()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TakeView {
    response: Response,
    /// Réponse impulsionnelle, crête à 1 : (ms après le départ du son, valeur).
    impulse: Vec<[f64; 2]>,
    quality: Quality,
}

/// Une position, de quoi juger la prise. `None` : pas encore faite.
#[tauri::command(async)]
pub fn read_capture_take(bench: State<Bench>, id: String, position: usize) -> Result<Option<TakeView>, String> {
    let mut open = bench.lock()?;
    let s = session(&mut open, &id)?;
    let Some(take) = s.store.take(position)? else { return Ok(None) };
    let (rate, distance) = (s.store.capture.sample_rate_hz, s.store.capture.mics[position].distance_m);
    let spectrum = s.window.spectrum(&mut Default::default(), &take, distance);
    let peak = take.samples.iter().fold(1e-30f32, |a, v| a.max(v.abs()));
    // Le plus fort de chaque tranche : un point sur dix raterait la crête.
    let slice = take.samples.len().div_ceil(DRAWN);
    let point = |(k, part): (usize, &[f32])| {
        let i = (0..part.len()).max_by(|a, b| part[*a].abs().total_cmp(&part[*b].abs())).unwrap_or(0);
        [1000.0 * (take.start_s + (k * slice + i) as f64 / rate), f64::from(part[i] / peak)]
    };
    Ok(Some(TakeView {
        response: simplify(&s.window.frequencies_hz(), &spectrum, take.timed, 48.0, distance / SPEED_OF_SOUND),
        impulse: take.samples.chunks(slice).enumerate().map(point).collect(),
        quality: take.quality(rate),
    }))
}

/// Écrit le relevé et rend la ligne à ajouter au dossier. La prise brute reste.
#[tauri::command(async)]
pub fn save_capture(app: AppHandle, bench: State<Bench>, id: String, set: SetFields) -> Result<MeasurementSet, String> {
    bench.idle()?;
    let mut open = bench.lock()?;
    let s = session(&mut open, &id)?;
    let data = s.store.into_set(&s.window)?;
    let hz = &data.frequencies_hz;
    set.save(&app, &s.speaker_id, &data, [hz[0].into(), hz[hz.len() - 1].into()], s.store.capture.simulated)
}

/// Écoute un calibreur posé sur le micro, et rend le niveau qu'aurait un signal
/// pleine échelle, dB SPL.
#[tauri::command(async)]
pub fn calibrate_microphone(bench: State<Bench>, wiring: Wiring, sample_rate_hz: u32) -> Result<f64, String> {
    let _reserved = bench.reserve()?;
    let wiring = Wiring { reference_channel: None, ..wiring };
    let heard = audio::record(&wiring, sample_rate_hz, &[], sample_rate_hz as usize)?.mic;
    spl_at_full_scale(&heard)
}

fn spl_at_full_scale(heard: &[f32]) -> Result<f64, String> {
    let square = heard.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / heard.len() as f64;
    let peak = f64::from(heard.iter().fold(0f32, |a, v| a.max(v.abs())));
    // Une sinusoïde a une crête √2 fois plus haute que sa valeur efficace.
    let amplitude = (2.0 * square).sqrt();
    if !(amplitude > 1e-4 && amplitude / peak > 0.85 && peak < 0.99) {
        return Err("pas de son pur de calibreur au micro : vérifie qu'il est en marche, bien posé, et sans saturer".into());
    }
    Ok(CALIBRATOR_DB - 20.0 * amplitude.log10())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sound_card_serves_one_measurement_at_a_time() {
        let bench = Bench::default();
        let first = bench.reserve().unwrap();
        assert!(bench.reserve().is_err() && bench.idle().is_err());
        drop(first);
        assert!(bench.idle().is_ok() && bench.reserve().is_ok());
    }

    #[test]
    fn a_calibrator_is_a_pure_tone() {
        let tone = |a: f64| -> Vec<f32> { (0..48_000).map(|i| (a * (i as f64 * 0.1309).sin()) as f32).collect() };
        assert!((spl_at_full_scale(&tone(0.1)).unwrap() - 114.0).abs() < 0.01);
        assert!(spl_at_full_scale(&tone(1e-6)).is_err());
        assert!(spl_at_full_scale(&tone(1.0)).is_err());
        let click: Vec<f32> = (0..48_000).map(|i| if i % 1000 == 0 { 0.5 } else { 0.0 }).collect();
        assert!(spl_at_full_scale(&click).is_err());
    }

    /// Du plan au ballon, comme le fait l'assistant : ce que la prédiction lit est l'enceinte
    /// simulée, et le ballon dit qu'elle l'est.
    #[test]
    fn a_series_becomes_the_balloon_of_the_speaker() {
        use grappe_acoustics::{Balloons, Directivity as Read};
        use grappe_core::{cabinet::CabinetModel, view::Subject};
        use grappe_loudspeaker::set::Reader;
        use std::io::Cursor;
        let cabinet: CabinetModel = serde_json::from_value(serde_json::json!({
            "id": "essai", "name": "Essai", "kind": "pointSource", "width": 400.0, "height": 600.0, "depth": 400.0, "massKg": 20.0,
            "bandHz": [60.0, 18000.0], "coverageHorizontalDeg": 90.0, "coverageVerticalDeg": 40.0,
        })).unwrap();
        let subject = Subject::Cabinet(&cabinet);
        let rate = 48_000.0;
        let sweep = Sweep { from_hz: 20.0, to_hz: 20_000.0, duration_s: 0.3, level_dbfs: -20.0 };
        let signal = sweep.samples(rate);
        for coverage in ["axis", "cuts", "balloon"] {
            let plan: Plan = serde_json::from_value(serde_json::json!({
                "coverage": coverage, "symmetry": "quarter", "stepDeg": 15.0, "widestDeg": 180.0, "distanceM": 3.0,
            })).unwrap();
            let folder = std::env::temp_dir().join(format!("serie-{coverage}-{}", std::process::id()));
            let mut store = Store::create(&folder, Capture {
                format_version: 1, id: "c".into(), mode: Mode::Bench, origin_id: "front".into(), simulated: true,
                sample_rate_hz: rate, sweep, mics: plan.mics().unwrap(),
            }).unwrap();
            let tail = ((LATENCY_S + KEPT_S) * rate) as usize;
            let frames = signal.len() + tail;
            let mut deconvolver = Deconvolver::new(&signal, frames);
            for (i, mic) in store.capture.mics.clone().iter().enumerate() {
                let [heard, reference] = simulated_take(&signal, frames, rate, mic);
                let response = deconvolver.response(&heard, Some(&reference));
                store.put(i, &Impulse::cut(&response, tail, rate, mic.distance_m, true)).unwrap();
            }
            let window = store.window(0.01).unwrap();
            let set = store.into_set(&window).unwrap();
            std::fs::remove_dir_all(&folder).unwrap();
            let mut bytes = Vec::new();
            set.write(&mut bytes).unwrap();
            let open = || Reader::open(Cursor::new(bytes.clone())).unwrap();
            let band_hz = [110.0, 19_000.0];
            let mut data = subject.new_data();
            data.measurements.push(MeasurementSet {
                id: "m".into(), name: "série".into(), origin_id: "front".into(), level: grappe_loudspeaker::Level::Relative, way: "Complet".into(),
                symmetry: Symmetry::Quarter, prediction_hz: (coverage != "axis").then_some(band_hz), far_field: false, source: String::new(),
                positions: set.mics.len(), band_hz, has_phase: set.has_phase, axis: open().axis().unwrap(), simulated: true,
            });
            data.check().unwrap();
            let (file, grain) = subject.make_balloon(&data, |_| Ok((open().mics()?, open().levels()?))).unwrap();
            assert!(file.synthetic && file.source.contains("relevés"));
            let made = Read::read(&grain).unwrap();
            assert!(made.is_synthetic() && made.notes().iter().any(|n| n.contains("enceinte simulée")), "{:?}", made.notes());
            let balloons = Balloons { imported: None, made: std::sync::Arc::new(made) };
            let (mics, levels) = subject.radiation(&balloons, 3.0).unwrap();
            let measured = open().levels().unwrap();
            let at = |levels: &Levels, mics: &[Mic], f: f64, plateau: f64, roll: f64| {
                let b = levels.frequencies_hz.iter().position(|x| (f64::from(*x) / f).log2().abs() < 0.01).unwrap();
                let i = mics.iter().position(|m| (m.plateau_deg - plateau).abs() < 1e-3 && (plateau == 0.0 || m.roll_deg == roll)).unwrap();
                f64::from(levels.band(b)[i])
            };
            // Dans l'axe : la réponse mesurée, au niveau moyen près.
            let axis = |f| (at(&levels, &mics, f, 0.0, 0.0) - at(&levels, &mics, 1000.0, 0.0, 0.0))
                - (at(&measured, &set.mics, f, 0.0, 0.0) - at(&measured, &set.mics, 1000.0, 0.0, 0.0));
            for f in [250.0, 4000.0, 8000.0, 16_000.0] {
                assert!(axis(f).abs() < 0.4, "{coverage}, axe à {f} Hz : {:.2} dB", axis(f));
            }
            // Autour : ce qu'a entendu le micro, là où il est passé.
            let around: &[(f64, f64)] = match coverage {
                "axis" => &[],
                "cuts" => &[(30.0, 0.0), (60.0, 0.0), (90.0, 180.0), (150.0, 0.0), (30.0, 90.0), (60.0, 270.0)],
                _ => &[(30.0, 0.0), (60.0, 45.0), (90.0, 90.0), (120.0, 135.0), (150.0, 300.0)],
            };
            for &(plateau, roll) in around {
                for f in [500.0, 2000.0, 8000.0] {
                    // Un quart de sphère suffit : l'image par symétrie est mesurée.
                    let folded = if roll <= 90.0 { roll } else if roll <= 180.0 { 180.0 - roll } else if roll <= 270.0 { roll - 180.0 } else { 360.0 - roll };
                    let gap = (at(&levels, &mics, f, plateau, roll) - at(&levels, &mics, f, 0.0, 0.0))
                        - (at(&measured, &set.mics, f, plateau, folded) - at(&measured, &set.mics, f, 0.0, 0.0));
                    assert!(gap.abs() < 1.0, "{coverage}, {plateau}° roulis {roll}°, {f} Hz : {gap:.2} dB");
                }
            }
        }
    }
}
