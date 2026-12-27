//! De la prise de son au relevé, avec l'enceinte simulée.

use grappe_loudspeaker::set::{Levels, Reader};
use grappe_loudspeaker::{Mic, Symmetry};
use grappe_measure::bench::simulated_take;
use grappe_measure::impulse::{Impulse, Window};
use grappe_measure::plan::{Coverage, Plan};
use grappe_measure::store::{Capture, Mode, Store};
use grappe_measure::sweep::{Deconvolver, Sweep};
use std::path::PathBuf;

const RATE: f64 = 48_000.0;
const SWEEP: Sweep = Sweep { from_hz: 20.0, to_hz: 20_000.0, duration_s: 1.0, level_dbfs: -20.0 };

fn take(mic: &Mic, timed: bool) -> Impulse {
    let played = SWEEP.samples(RATE);
    let recorded = played.len() + RATE as usize / 2;
    let [heard, reference] = simulated_take(&played, recorded, RATE, mic);
    let response = Deconvolver::new(&played, recorded).response(&heard, timed.then_some(&reference[..]));
    Impulse::cut(&response, recorded - played.len(), RATE, mic.distance_m, timed)
}

fn spectrum(window: &Window, take: &Impulse, distance_m: f64) -> Vec<(f64, f64, f64)> {
    let z = window.spectrum(&mut realfft::RealFftPlanner::new(), take, distance_m);
    let read = |(f, z): (&f32, &[f32; 2])| {
        let level = 10.0 * (z[0] * z[0] + z[1] * z[1]).log10();
        (f64::from(*f), f64::from(level), f64::from(z[1].atan2(z[0]).to_degrees()))
    };
    window.frequencies_hz().iter().zip(&z).map(read).collect()
}

fn at(curve: &[(f64, f64, f64)], hz: f64) -> (f64, f64) {
    let p = curve.iter().min_by(|a, b| (a.0 - hz).abs().total_cmp(&(b.0 - hz).abs())).unwrap();
    (p.1, p.2)
}

fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("grappe-measure-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    path
}

fn capture(mode: Mode, mics: Vec<Mic>) -> Capture {
    Capture {
        format_version: 1, id: "a".into(), mode, origin_id: "front".into(), simulated: true,
        sample_rate_hz: RATE, sweep: SWEEP, mics,
    }
}

#[test]
fn a_sweep_gives_back_level_delay_and_no_floor() {
    let mic = Mic::new(0.0, 0.0, 2.0);
    let take = take(&mic, true);
    let q = take.quality(RATE);
    assert!((q.heard_at_m.unwrap() - 2.0).abs() < 0.01, "{q:?}");
    assert!(q.dynamic_db > 60.0, "{q:?}");
    // À 2 m, l'enceinte simulée rend 0,25 : −12,04 dB. Le sol arrive à 12 ms.
    let clean = spectrum(&Window::new(RATE, 0.010, [20.0, 20_000.0]).unwrap(), &take, 2.0);
    for hz in [200.0, 1000.0, 4000.0] {
        assert!((at(&clean, hz).0 + 12.04).abs() < 0.3, "{hz} Hz : {}", at(&clean, hz).0);
    }
    // Une fenêtre de 10 ms ne dit rien sous 100 Hz.
    assert!(clean[0].0 >= 100.0 && clean[0].0 < 106.0);
    // La phase contient le trajet, à l'échantillon près.
    let travel = (2.0 / 343.2 * RATE).round() / RATE;
    let left = (at(&clean, 1000.0).1 + 360.0 * clean.iter().map(|p| p.0).min_by(|a, b| (a - 1000.0).abs().total_cmp(&(b - 1000.0).abs())).unwrap() * travel).rem_euclid(360.0);
    assert!(left.min(360.0 - left) < 5.0, "{left}");
    // Assez longue pour garder le sol, elle montre son peigne.
    let echo = spectrum(&Window::new(RATE, 0.080, [20.0, 20_000.0]).unwrap(), &take, 2.0);
    let ripple: Vec<f64> = echo.iter().filter(|p| p.0 > 900.0 && p.0 < 1100.0).map(|p| p.1).collect();
    let spread = ripple.iter().copied().fold(f64::MIN, f64::max) - ripple.iter().copied().fold(f64::MAX, f64::min);
    assert!(spread > 4.0, "{spread}");
}

#[test]
fn without_a_reference_the_level_holds_and_the_delay_is_not_claimed() {
    let mic = Mic::new(0.0, 0.0, 2.0);
    let take = take(&mic, false);
    assert!(!take.timed && take.quality(RATE).heard_at_m.is_none());
    let curve = spectrum(&Window::new(RATE, 0.010, [20.0, 20_000.0]).unwrap(), &take, 2.0);
    assert!((at(&curve, 1000.0).0 + 12.04).abs() < 0.3);
}

#[test]
fn a_calibrated_microphone_reads_spl() {
    let mut take = take(&Mic::new(0.0, 0.0, 2.0), true);
    take.spl_offset_db = Some(100.0);
    let curve = spectrum(&Window::new(RATE, 0.010, [20.0, 20_000.0]).unwrap(), &take, 2.0);
    assert!((at(&curve, 1000.0).0 - 87.96).abs() < 0.3);
}

#[test]
fn a_plan_visits_every_place_once_and_starts_on_axis() {
    let plan = |coverage, symmetry, step_deg, widest_deg| Plan { coverage, symmetry, step_deg, widest_deg, distance_m: 3.0 };
    let count = |p: Plan| p.mics().unwrap().len();
    // Les deux pôles ne comptent qu'une fois.
    assert_eq!(count(plan(Coverage::Balloon, Symmetry::Quarter, 2.0, 180.0)), 46 * 89 + 2);
    assert_eq!(count(plan(Coverage::Balloon, Symmetry::None, 2.0, 180.0)), 180 * 89 + 2);
    assert_eq!(count(plan(Coverage::Balloon, Symmetry::LeftRight, 10.0, 90.0)), 19 * 9 + 1);
    assert_eq!(count(plan(Coverage::Balloon, Symmetry::TopBottom, 10.0, 90.0)), 19 * 9 + 1);
    assert_eq!(count(plan(Coverage::Horizontal, Symmetry::None, 5.0, 180.0)), 72);
    assert_eq!(count(plan(Coverage::Axis, Symmetry::None, 10.0, 180.0)), 1);
    assert_eq!(count(plan(Coverage::Cuts, Symmetry::Quarter, 5.0, 90.0)), 37);
    let mics = plan(Coverage::Balloon, Symmetry::None, 10.0, 180.0).mics().unwrap();
    assert_eq!(mics[0], Mic::new(0.0, 0.0, 3.0));
    let mut places: Vec<_> = mics.iter().map(|m| m.direction().to_array().map(|v| (v * 1e6).round() as i64)).collect();
    places.sort_unstable();
    places.dedup();
    assert_eq!(places.len(), mics.len());
    assert!(plan(Coverage::Balloon, Symmetry::None, 7.0, 180.0).mics().is_err());
    assert!(plan(Coverage::Balloon, Symmetry::None, 0.0, 180.0).mics().is_err());
}

#[test]
fn an_interrupted_run_resumes_and_becomes_a_set() {
    let path = folder("resume");
    let mics = Plan { coverage: Coverage::Horizontal, symmetry: Symmetry::LeftRight, step_deg: 45.0, widest_deg: 90.0, distance_m: 2.0 }.mics().unwrap();
    let mut store = Store::create(&path, capture(Mode::Bench, mics.clone())).unwrap();
    assert!(store.into_set(&store.window(0.01).unwrap()).is_err());
    let first = take(&mics[0], true);
    store.put(0, &first).unwrap();
    store.put(2, &take(&mics[2], true)).unwrap();
    drop(store);

    let store = Store::open(&path).unwrap();
    assert_eq!(store.done, [true, false, true]);
    assert_eq!(store.take(0).unwrap().unwrap().samples, first.samples);
    assert_eq!(store.take(0).unwrap().unwrap().start_s, first.start_s);
    assert!(store.take(1).unwrap().is_none());
    let window = store.window(0.01).unwrap();
    let live = store.levels(&window).unwrap();
    let mut bytes = Vec::new();
    store.into_set(&window).unwrap().write(&mut bytes).unwrap();
    let mut set = Reader::open(std::io::Cursor::new(bytes)).unwrap();
    assert!(set.has_phase());
    assert_eq!(set.mics().unwrap(), mics);
    assert!(set.response(1, false).unwrap().is_none());
    // Ce qu'on voit pendant la prise est ce qui est enregistré.
    let saved: Levels = set.levels().unwrap();
    assert!(saved.db.iter().zip(&live.db).all(|(a, b)| a == b || (a.is_nan() && b.is_nan())));
    // Hors axe, l'aigu baisse plus que le grave.
    let last = saved.frequencies_hz.len() - 1;
    let drop = |b: usize| saved.band(b)[0] - saved.band(b)[2];
    assert!(drop(last) > drop(0) + 6.0);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn points_can_be_moved_removed_and_added_without_losing_a_take() {
    let path = folder("points");
    let m = |h: f64| Mic::new(h, 0.0, 2.0);
    let mut store = Store::create(&path, capture(Mode::Points, vec![m(0.0), m(30.0), m(60.0)])).unwrap();
    let kept = take(&m(60.0), true);
    store.put(2, &kept).unwrap();
    store.put(0, &take(&m(0.0), true)).unwrap();
    // La première part, la dernière est corrigée, une autre s'ajoute.
    store.arrange(&[(m(30.0), Some(1)), (m(65.0), Some(2)), (m(90.0), None)]).unwrap();
    assert_eq!(store.done, [false, true, false]);
    let store = Store::open(&path).unwrap();
    assert_eq!(store.done, [false, true, false]);
    assert_eq!(store.take(1).unwrap().unwrap().samples, kept.samples);
    let set = store.into_set(&store.window(0.01).unwrap()).unwrap();
    assert_eq!(set.mics, [m(65.0)]);
    std::fs::remove_dir_all(path).unwrap();
}

/// Le grave passe par toute la chaîne : sweep, fenêtre longue, relevé, phase par bande.
#[test]
fn a_low_set_keeps_the_phase_between_two_drivers() {
    let path = folder("low");
    let sweep = Sweep { from_hz: 20.0, to_hz: 2000.0, duration_s: 2.0, level_dbfs: -20.0 };
    let mics: Vec<Mic> = [0.0, 60.0, -60.0, 120.0].map(|h| Mic::new(h, 0.0, 3.0)).to_vec();
    let mut store = Store::create(&path, Capture { sweep, ..capture(Mode::Points, mics.clone()) }).unwrap();
    // À gauche en direct, à droite derrière un filtre du premier ordre à 225 Hz.
    let ranges = |m: &Mic| [0.33, -0.33].map(|y| (m.direction() * m.distance_m - glam::DVec3::Y * y).length());
    let played = sweep.samples(RATE);
    let recorded = played.len() + RATE as usize / 2;
    let keep = (-std::f64::consts::TAU * 225.0 / RATE).exp();
    for (i, mic) in mics.iter().enumerate() {
        let mut heard = vec![0f32; recorded];
        let mut low = 0.0;
        let filtered: Vec<f64> = played.iter().map(|v| { low = f64::from(*v) * (1.0 - keep) + low * keep; low }).collect();
        let direct: Vec<f64> = played.iter().map(|v| f64::from(*v)).collect();
        for (signal, r) in [&direct, &filtered].into_iter().zip(ranges(mic)) {
            let first = (r / 343.2 * RATE).round() as usize;
            heard.iter_mut().skip(first).zip(signal).for_each(|(o, v)| *o += (v / r) as f32);
        }
        let reference: Vec<f32> = played.iter().copied().chain(std::iter::repeat(0.0)).take(recorded).collect();
        let response = Deconvolver::new(&played, recorded).response(&heard, Some(&reference));
        store.put(i, &Impulse::cut(&response, recorded - played.len(), RATE, 3.0, true)).unwrap();
    }
    let mut bytes = Vec::new();
    store.into_set(&store.window(0.1).unwrap()).unwrap().write(&mut bytes).unwrap();
    let mut set: grappe_loudspeaker::MeasurementSet = serde_json::from_value(serde_json::json!({
        "id": "a", "name": "a", "originId": "front", "level": {"kind": "relative"}, "way": "Grave", "symmetry": "none",
        "source": "", "positions": 4, "bandHz": [20, 2000], "hasPhase": true,
    })).unwrap();
    let read = |set: &_| Reader::open(std::io::Cursor::new(&bytes)).unwrap().for_balloon(set).unwrap().1;
    let levels = read(&set);
    let phases = levels.phases_deg.as_ref().unwrap();
    for (b, f) in levels.frequencies_hz.iter().map(|f| f64::from(*f)).enumerate().filter(|(_, f)| (40.0..500.0).contains(f)) {
        for (i, mic) in mics.iter().enumerate() {
            let k = std::f64::consts::TAU * f / 343.2;
            let [left, right] = ranges(mic);
            // Somme de deux vecteurs, trajet de 3 m retiré.
            let shift = (f / 225.0).atan();
            let gain = 1.0 / (1.0 + (f / 225.0).powi(2)).sqrt();
            let (a, c) = ((3.0 - left) * k, (3.0 - right) * k - shift);
            let (re, im) = (a.cos() / left + gain * c.cos() / right, a.sin() / left + gain * c.sin() / right);
            let off = (f64::from(phases[b * 4 + i]) - im.atan2(re).to_degrees() + 180.0).rem_euclid(360.0) - 180.0;
            // Un son arrondi à l'échantillon près, au bord d'un creux.
            assert!(off.abs() < 5.0, "{f:.0} Hz, {mic:?} : {off:.1}°");
            let db = f64::from(levels.band(b)[i]) - 10.0 * (re * re + im * im).log10();
            assert!(db.abs() < 0.6, "{f:.0} Hz, {mic:?} : {db:.2} dB");
        }
    }
    set.way = "Complet".into();
    assert!(read(&set).phases_deg.is_none());
    std::fs::remove_dir_all(path).unwrap();
}
