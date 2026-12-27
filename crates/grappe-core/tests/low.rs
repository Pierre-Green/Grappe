//! Le grave d'une enceinte à guide, relevé avec sa phase. L'enceinte est simulée et fausse
//! exprès : deux haut-parleurs côte à côte, dont un filtre du premier ordre coupe l'un à 225 Hz.

use glam::DVec3;
use grappe_acoustics::source::{Balloons, PlacedSource, Radiator};
use grappe_acoustics::Directivity;
use grappe_core::speaker::SpeakerModel;
use grappe_core::view::Subject;
use grappe_loudspeaker::set::{Levels, Reader, Set};
use grappe_loudspeaker::{axes, Level, MeasurementSet, Mic, Origin, SpeakerData, Symmetry};
use num_complex::Complex64;
use std::f64::consts::TAU;
use std::io::Cursor;
use std::sync::Arc;

const SPEED: f64 = 343.2;

fn speaker() -> SpeakerModel {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../src-tauri/assets/speakers/sa303-isophase.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// Repère de l'enceinte, m : la face avant est à x = 0,35.
fn drivers(point: DVec3, f: f64) -> Complex64 {
    let one = |y: f64, gain: Complex64| {
        let r = point.distance(DVec3::new(0.35, y, 0.0));
        gain * Complex64::from_polar(1.0 / r, -TAU * f / SPEED * r)
    };
    one(0.33, Complex64::ONE) + one(-0.33, 1.0 / Complex64::new(1.0, f / 225.0))
}

/// Le banc tourne autour d'un point qui n'est ni la face avant, ni le centre.
fn origin() -> Origin {
    Origin { id: "banc".into(), name: "Axe du banc".into(), position_mm: [100.0, 50.0, -30.0], azimuth_deg: 0.0, elevation_deg: 0.0 }
}

fn place(o: &Origin, mic: &Mic) -> DVec3 {
    let [x, y, z] = axes(o.azimuth_deg, o.elevation_deg);
    let d = mic.direction();
    DVec3::from(o.position_mm) / 1000.0 + (x * d.x + y * d.y + z * d.z) * mic.distance_m
}

fn sphere(radius: f64) -> Vec<Mic> {
    let around = (1..18).flat_map(|p| (0..24).map(move |r| Mic::new(f64::from(p) * 10.0, f64::from(r) * 15.0, radius)));
    [Mic::new(0.0, 0.0, radius)].into_iter().chain(around).chain([Mic::new(180.0, 0.0, radius)]).collect()
}

fn capture(mics: Vec<Mic>, has_phase: bool) -> Vec<u8> {
    let frequencies_hz: Vec<f32> = (10..400).map(|i| i as f32 * 3.0).collect();
    let spectrum = mics.iter().flat_map(|m| {
        let at = place(&origin(), m);
        frequencies_hz.iter().map(move |f| drivers(at, f64::from(*f))).map(|v| [v.re as f32, v.im as f32]).collect::<Vec<_>>()
    }).collect();
    let mut out = Vec::new();
    Set { frequencies_hz, mics, has_phase, spectrum }.write(&mut out).unwrap();
    out
}

fn set(id: &str, way: &str) -> MeasurementSet {
    MeasurementSet {
        id: id.into(), name: id.into(), origin_id: "banc".into(), level: Level::Relative, way: way.into(), symmetry: Symmetry::None,
        prediction_hz: Some([40.0, 1100.0]), far_field: false, axis: None, simulated: false, source: "essai".into(),
        positions: 0, band_hz: [30.0, 1200.0], has_phase: true,
    }
}

fn data(speaker: &SpeakerModel, sets: Vec<MeasurementSet>) -> SpeakerData {
    let mut data = Subject::Speaker(speaker).new_data();
    data.origins.push(origin());
    data.measurements = sets;
    data
}

fn balloon(speaker: &SpeakerModel, data: &SpeakerData, file: &[u8]) -> Balloons {
    let read = |set: &MeasurementSet| Reader::open(Cursor::new(file))?.for_balloon(set);
    let bytes = Subject::Speaker(speaker).make_balloon(data, read).unwrap().1;
    Balloons { imported: None, made: Arc::new(Directivity::read(&bytes).unwrap()) }
}

fn pressure(speaker: &SpeakerModel, balloons: &Balloons, point: DVec3, f: f64) -> Complex64 {
    let (pattern, band_hz) = Subject::Speaker(speaker).pattern().unwrap();
    let source = PlacedSource {
        origin: DVec3::X * 0.35, center: DVec3::ZERO, forward: DVec3::X, up: DVec3::Z, balloons, pattern, gain: 1.0, delay_s: 0.0, band_hz,
    };
    let p = Radiator::new(source, f, SPEED, 0.0).pressure(point);
    Complex64::new(p.re, p.im)
}

/// Là où le grave joue seul, le ballon rend l'enceinte à toute distance, niveau et phase.
#[test]
fn an_asymmetric_low_end_comes_back_with_its_phase() {
    let s = speaker();
    let data = data(&s, vec![set("grave", "Grave")]);
    let full = capture(sphere(10.0), true);
    let small = Reader::open(Cursor::new(&full)).unwrap().reduced(true).unwrap();
    // À 3 m, le haut-parleur le plus proche du micro compte trop, et rien ne permet de le savoir.
    let near = capture(sphere(3.0), true);
    for (file, most_db, most_deg) in [(&full, 0.15, 3.0), (&small, 0.15, 3.0), (&near, 0.5, 11.0)] {
        let made = balloon(&s, &data, file);
        for f in [50.0, 100.0, 125.0] {
            let front = |p: DVec3| p + DVec3::X * 0.35;
            // Comparé au grave droit devant et de loin, comme le ballon.
            let far = front(DVec3::X * 1000.0);
            let scale = pressure(&s, &made, far, f) / drivers(far, f);
            for distance in [6.0, 30.0] {
                for (azimuth, elevation) in [(0.0, 0.0), (45.0, 0.0), (-45.0, 0.0), (90.0, 0.0), (-90.0, 0.0), (135.0, 30.0), (-135.0, -40.0), (180.0, 0.0)] {
                    let point = front(axes(azimuth, elevation)[0] * distance);
                    let ratio = pressure(&s, &made, point, f) / (drivers(point, f) * scale);
                    let (db, deg) = (20.0 * ratio.norm().log10(), ratio.arg().to_degrees());
                    assert!(db.abs() < most_db && deg.abs() < most_deg, "{f} Hz, {distance} m, {azimuth}°/{elevation}° : {db:.2} dB, {deg:.1}°");
                }
            }
        }
    }
    // L'enceinte n'est vraiment pas symétrique : le ballon supposé se tromperait.
    let point = |a| axes(a, 0.0)[0] * 30.0;
    assert!(20.0 * (drivers(point(80.0), 200.0).norm() / drivers(point(-80.0), 200.0).norm()).log10().abs() > 1.0);
}

/// Le raccord somme le grave réel et le guide : la valeur dans l'axe reste celle de la fiche.
#[test]
fn the_axis_stays_flat_and_the_guide_is_untouched() {
    let s = speaker();
    let file = capture(sphere(3.0), true);
    let (with, without) = (balloon(&s, &data(&s, vec![set("grave", "Grave")]), &file), balloon(&s, &data(&s, vec![]), &file));
    let level = |b, p, f| 20.0 * pressure(&s, b, p, f).norm().log10();
    let ahead = DVec3::X * 1000.0;
    for f in [80.0, 250.0, 400.0, 630.0, 4000.0] {
        assert!((level(&with, ahead, f) - level(&without, ahead, f)).abs() < 0.1, "{f} Hz");
    }
    let side = axes(50.0, 0.0)[0] * 30.0;
    assert!((level(&with, side, 4000.0) - level(&without, side, 4000.0)).abs() < 0.05);
}

/// Deux coupes, sans phase, avec des trous, ou un axe manquant : dit, jamais inventé.
#[test]
fn a_partial_low_set_is_used_and_said_or_refused() {
    let s = speaker();
    let data = data(&s, vec![set("grave", "grave ")]);
    let notes = |file: &[u8]| {
        let read = |set: &MeasurementSet| Reader::open(Cursor::new(file))?.for_balloon(set);
        let bytes = Subject::Speaker(&s).make_balloon(&data, read)?.1;
        Ok::<_, String>(Directivity::read(&bytes)?.notes().join("\n"))
    };
    let cut: Vec<Mic> = (0..36).map(|h| Mic::new(f64::from(h) * 10.0, 0.0, 3.0)).collect();
    assert!(notes(&capture(cut.clone(), true)).unwrap().contains("niveau et phase"));
    assert!(notes(&capture(cut.clone(), false)).unwrap().contains("sans phase"));
    assert!(notes(&capture(cut[1..].to_vec(), true)).unwrap_err().contains("dans l'axe"));
    // Un relevé de grave ne change rien à une enceinte sans raccord.
    let mut plain = speaker();
    plain.acoustics.omni_below_hz = None;
    assert!(grappe_acoustics::Low::set(Subject::Speaker(&plain).pattern().unwrap().0, &data).is_none());
}

/// Déplacer l'origine du relevé change le ballon ; les autres relevés gardent leur empreinte.
#[test]
fn only_a_low_set_adds_to_the_fingerprint_and_to_the_reduced_file() {
    let s = speaker();
    let basis = |d: &SpeakerData| Subject::Speaker(&s).balloon_basis(d).unwrap();
    let moved = |way: &str| {
        let mut d = data(&s, vec![set("a", way)]);
        let before = basis(&d);
        d.origins[1].position_mm[0] += 10.0;
        before != basis(&d)
    };
    assert!(moved("Grave") && !moved("Complet"));
    let full = capture(sphere(3.0), true);
    let reduced = |phase| Reader::open(Cursor::new(&full)).unwrap().reduced(phase).unwrap();
    assert!(reduced(true).len() > reduced(false).len());
    let again = Reader::open(Cursor::new(reduced(true))).unwrap().reduced(true).unwrap();
    assert_eq!(again, reduced(true));
    let read = |file: Vec<u8>, way| -> Levels { Reader::open(Cursor::new(file)).unwrap().for_balloon(&set("a", way)).unwrap().1 };
    assert!(read(reduced(true), "Complet").phases_deg.is_none() && read(reduced(false), "Grave").phases_deg.is_none());
}
