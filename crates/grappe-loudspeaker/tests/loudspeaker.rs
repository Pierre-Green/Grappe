//! Le dossier d'une enceinte : positions de micro, relevés, directivité.

use glam::DVec3;
use grappe_loudspeaker::directivity::{directivity, Plane};
use grappe_loudspeaker::response::complex;
use grappe_loudspeaker::set::{Reader, Set};
use grappe_loudspeaker::{Level, MeasurementSet, Mic, MicAngles, SpeakerData, Symmetry};
use std::io::Cursor;

fn near(a: DVec3, b: [f64; 3]) {
    assert!((a - DVec3::from(b)).length() < 1e-6, "{a} pour {b:?}");
}

fn measurement(id: &str) -> MeasurementSet {
    MeasurementSet {
        id: id.into(), name: id.into(), origin_id: "front".into(), level: Level::Relative, way: "Complet".into(),
        symmetry: Symmetry::None, source: String::new(), positions: 1, band_hz: [100.0, 10_000.0], has_phase: false,
        prediction_hz: None, far_field: false, axis: None, simulated: false,
    }
}

/// Un relevé dont le niveau et la phase dépendent de la position et de la fréquence.
fn set(mics: Vec<Mic>, frequencies: Vec<f32>, at: impl Fn(&Mic, f64) -> (f64, f64)) -> Set {
    let spectrum = mics
        .iter()
        .flat_map(|m| frequencies.iter().map(|f| at(m, f64::from(*f))).collect::<Vec<_>>())
        .map(|(db, phase)| complex(db, phase))
        .collect();
    Set { frequencies_hz: frequencies, mics, has_phase: true, spectrum }
}

fn stored(set: &Set) -> Reader<Cursor<Vec<u8>>> {
    let mut bytes = Vec::new();
    set.write(&mut bytes).unwrap();
    Reader::open(Cursor::new(bytes)).unwrap()
}

fn grid(plateau_step: usize, rolls: impl Iterator<Item = usize> + Clone) -> Vec<Mic> {
    (0..=180)
        .step_by(plateau_step)
        .flat_map(|p| rolls.clone().map(move |r| Mic::new(p as f64, r as f64, 1.0)))
        .collect()
}

#[test]
fn the_bench_angles_point_where_they_should() {
    let at = |p, r| Mic::new(p, r, 1.0).direction();
    near(at(0.0, 37.0), [1.0, 0.0, 0.0]);
    near(at(90.0, 0.0), [0.0, 1.0, 0.0]);
    near(at(90.0, 90.0), [0.0, 0.0, 1.0]);
    near(at(180.0, 0.0), [-1.0, 0.0, 0.0]);
    // De −180 à 180 ou de 0 à 360, c'est le même tour.
    assert_eq!(Mic::new(-30.0, 0.0, 1.0), Mic::new(330.0, 0.0, 1.0));
    near(at(-90.0, 0.0), [0.0, -1.0, 0.0]);
    assert_eq!(Mic::new(-180.0, 0.0, 1.0), Mic::new(180.0, 0.0, 1.0));
}

#[test]
fn a_set_survives_the_disk() {
    let mics = grid(30, (0..=90).step_by(45));
    let s = set(mics.clone(), (1..=400).map(|i| i as f32 * 50.0).collect(), |m, f| {
        (90.0 - m.plateau_deg / 10.0 - f / 1000.0, m.roll_deg / 2.0)
    });
    let mut r = stored(&s);
    assert_eq!(r.mics().unwrap(), mics);
    let c = r.response(7, false).unwrap().unwrap();
    // Les graves gardent chaque point ; les aigus sont regroupés.
    assert_eq!(c.frequencies_hz[..3], [50.0, 100.0, 150.0]);
    assert!(c.frequencies_hz.len() < 250, "{}", c.frequencies_hz.len());
    let m = mics[7];
    for ((f, db), phase) in c.frequencies_hz.iter().zip(&c.levels_db).zip(c.phases_deg.as_ref().unwrap()) {
        assert!((db - (90.0 - m.plateau_deg / 10.0 - f / 1000.0)).abs() < 0.01, "{f} Hz : {db}");
        assert!((phase - m.roll_deg / 2.0).abs() < 0.01, "{f} Hz : {phase}");
    }
    assert!(r.response(mics.len(), false).is_err());
    // Un retard pur s'annule.
    let late = set(mics, (1..=400).map(|i| i as f32 * 50.0).collect(), |_, f| (0.0, -360.0 * f / 343.2));
    let flat = stored(&late).response(0, true).unwrap().unwrap();
    assert!(flat.phases_deg.unwrap().iter().all(|p| p.abs() < 0.1));
}

#[test]
fn bands_simplify_without_losing_energy() {
    let s = set(vec![Mic::new(0.0, 0.0, 1.0)], (1..=8000).map(|i| i as f32 * 2.5).collect(), |_, f| {
        (if f < 1000.0 { 80.0 } else { 90.0 }, 0.0)
    });
    let fine = stored(&s).levels().unwrap();
    for per_octave in [24, 12, 6, 3] {
        let l = fine.simplified(per_octave).unwrap();
        let k = l.frequencies_hz.iter().position(|f| (f - 1000.0).abs() < 0.1).expect("centrée sur 1 kHz");
        let step = f64::from(l.frequencies_hz[k + 1] / l.frequencies_hz[k]).log2();
        assert!((step - 1.0 / per_octave as f64).abs() < 1e-4);
        assert!((l.band(k - 1)[0] - 80.0).abs() < 0.01 && (l.band(k + 1)[0] - 90.0).abs() < 0.01, "{per_octave}");
        assert!((l.band(k)[0] - 87.4).abs() < 0.4, "moitié-moitié : {}", l.band(k)[0]);
    }
    assert!(fine.simplified(5).is_err());
}

#[test]
fn a_quarter_of_the_sphere_gives_both_full_cuts() {
    // −3 dB tous les 30° à l'horizontale, deux fois plus serré à la verticale.
    let level = |m: &Mic, _: f64| (80.0 - m.plateau_deg / if m.roll_deg == 90.0 { 5.0 } else { 10.0 }, 0.0);
    let s = set(grid(10, (0..=90).step_by(30)), vec![500.0, 1000.0, 2000.0], level);
    let mut r = stored(&s);
    let levels = r.levels().unwrap();
    let d = directivity(r.mics().unwrap(), &levels, Symmetry::Quarter);
    assert_eq!(d.triangles.len(), 18 * 3 * 6);
    for (plane, expected) in [(Plane::Horizontal, 120.0), (Plane::Vertical, 60.0)] {
        let cut = d.cuts.iter().find(|c| c.plane == plane).unwrap();
        let angles: Vec<f64> = cut.points.iter().map(|p| p.angle_deg).collect();
        assert_eq!(angles, (-18..=18).map(|i| f64::from(i) * 10.0).collect::<Vec<_>>());
        assert!(cut.coverage_deg.iter().all(|c| (c.unwrap() - expected).abs() < 1e-3), "{:?}", cut.coverage_deg);
    }
    // Sans symétrie, il manque un côté : pas d'ouverture.
    let half = directivity(s.mics.clone(), &levels, Symmetry::None);
    assert!(half.cuts.iter().all(|c| c.coverage_deg.iter().all(Option::is_none)));
}

#[test]
fn a_full_turn_closes_and_the_axis_needs_one_shot() {
    let mut mics = vec![Mic::new(0.0, 0.0, 1.0)];
    mics.extend((1..=17).flat_map(|p| (0..12).map(move |r| Mic::new(f64::from(p) * 10.0, f64::from(r) * 30.0, 1.0))));
    let s = set(mics, vec![500.0, 2000.0], |_, _| (0.0, 0.0));
    let levels = stored(&s).levels().unwrap();
    assert_eq!(directivity(s.mics, &levels, Symmetry::None).triangles.len(), 17 * 12 * 6);
}

#[test]
fn a_single_cut_is_not_a_balloon() {
    let mics: Vec<Mic> = (-18..=18).map(|a| Mic::new(f64::from(a) * 5.0, 0.0, 1.0)).collect();
    let s = set(mics, vec![500.0, 1000.0, 2000.0], |_, _| (0.0, 0.0));
    let levels = stored(&s).levels().unwrap();
    let d = directivity(s.mics, &levels, Symmetry::None);
    assert!(d.triangles.is_empty());
    assert_eq!((d.cuts.len(), d.cuts[0].plane, d.cuts[0].points.len()), (1, Plane::Horizontal, 37));
}

#[test]
fn a_missing_position_stays_missing() {
    let mut s = set(grid(90, 0..1), vec![500.0, 1000.0, 2000.0], |_, _| (0.0, 0.0));
    s.spectrum[3..6].fill([f32::NAN; 2]);
    let mut r = stored(&s);
    assert!(r.response(1, false).unwrap().is_none() && r.response(2, false).unwrap().is_some());
    let l = r.levels().unwrap().simplified(3).unwrap();
    assert!(l.band(0)[1].is_nan() && l.band(0)[2].abs() < 1e-4);
    let d = directivity(r.mics().unwrap(), &l, Symmetry::None);
    assert!(d.peak_db[0].abs() < 1e-4);
}

#[test]
fn a_damaged_set_is_refused_when_opened() {
    let s = set(grid(90, 0..1), vec![500.0, 1000.0, 2000.0], |_, _| (0.0, 0.0));
    let mut bytes = Vec::new();
    s.write(&mut bytes).unwrap();
    assert_eq!(bytes.len() % 64, 0);
    let refused = |b: Vec<u8>| assert!(Reader::open(Cursor::new(b)).is_err());
    refused(bytes[..bytes.len() - 64].to_vec());
    refused(bytes[..20].to_vec());
    refused(b"SPKSET02".iter().chain(&bytes[8..]).copied().collect());
    let mut wild = bytes;
    let at = wild.windows(6).position(|w| w == b"[3,3,2").unwrap();
    wild[at + 1] = b'9';
    refused(wild);
}

#[test]
fn a_broken_file_is_refused() {
    let good = SpeakerData::new("essai", DVec3::X * 350.0);
    good.check().unwrap();
    let refused = |change: &dyn Fn(&mut SpeakerData)| {
        let mut d = good.clone();
        change(&mut d);
        assert!(d.check().is_err(), "{d:?}");
    };
    refused(&|d| d.format_version = 2);
    refused(&|d| d.origins.clear());
    refused(&|d| d.speaker_id = "../ailleurs".into());
    refused(&|d| d.measurements.push(measurement("../m")));
    refused(&|d| d.measurements = vec![measurement("m"), measurement("m")]);
    refused(&|d| {
        d.measurements.push(measurement("m"));
        d.origins[0].id = "autre".into();
    });
    let json = serde_json::to_string(&good).unwrap();
    assert_eq!(serde_json::from_str::<SpeakerData>(&json).unwrap(), good);
}

#[test]
fn a_place_reads_the_same_in_both_systems() {
    let at = |h: f64, v: f64| MicAngles { horizontal_deg: h, vertical_deg: v, distance_m: 2.0 };
    for (h, v, off_axis, roll) in [
        (0.0, 0.0, 0.0, 0.0), (30.0, 0.0, 30.0, 0.0), (-30.0, 0.0, 30.0, 180.0), (0.0, 20.0, 20.0, 90.0),
        (0.0, -20.0, 20.0, 270.0), (180.0, 0.0, 180.0, 0.0), (0.0, 90.0, 90.0, 90.0), (180.0, 30.0, 150.0, 90.0),
    ] {
        let mic = Mic::from_angles(&at(h, v));
        assert_eq!((mic.plateau_deg, mic.roll_deg), (off_axis, roll), "{h} {v}");
        assert_eq!(mic.angles(), at(h, v));
    }
    // Aller et retour partout, et derrière en passant par-dessus.
    for mic in grid(5, (0..360).step_by(5)) {
        near(Mic::from_angles(&mic.angles()).direction(), mic.direction().into());
    }
    assert_eq!(Mic::from_angles(&at(0.0, 120.0)).angles(), at(180.0, 60.0));
}

#[test]
fn a_grid_in_horizontal_and_vertical_is_a_balloon_too() {
    let mics: Vec<Mic> = (-9..=9)
        .flat_map(|v| (-17..=18).map(move |h| MicAngles { horizontal_deg: f64::from(h) * 10.0, vertical_deg: f64::from(v) * 10.0, distance_m: 1.0 }))
        .map(|a| Mic::from_angles(&a))
        .collect();
    let mut file = stored(&set(mics, vec![500.0, 1000.0, 2000.0], |_, _| (90.0, 0.0)));
    let d = directivity(file.mics().unwrap(), &file.levels().unwrap(), Symmetry::None);
    // 18 bandes de 36 carrés : la sphère est fermée.
    assert_eq!(d.triangles.len(), 18 * 36 * 6);
    assert_eq!(d.cuts.len(), 2);
}

/// La réponse dans l'axe survit à un projet, qui ne garde pas les courbes complètes.
#[test]
fn the_axis_of_a_set_is_copied_without_its_travel_time() {
    let hz: Vec<f32> = (1..=400).map(|i| 50.0 * i as f32).collect();
    let at = |m: &Mic, f: f64| (90.0 - m.plateau_deg, -360.0 * f * m.distance_m / 343.2 + 40.0);
    let mics = vec![Mic::new(30.0, 0.0, 2.0), Mic::new(0.0, 0.0, 2.0)];
    let axis = stored(&set(mics.clone(), hz.clone(), at)).axis().unwrap().unwrap();
    assert_eq!(axis.distance_m, 2.0);
    assert!(axis.levels_db.iter().all(|l| (l - 90.0).abs() < 0.02));
    assert!(axis.phases_deg.as_ref().unwrap().iter().all(|p| (p - 40.0).abs() < 0.2));
    assert!(stored(&set(mics[..1].to_vec(), hz, at)).axis().unwrap().is_none());

    let mut data = SpeakerData::new("essai", DVec3::ZERO);
    data.measurements.push(MeasurementSet { axis: Some(axis), ..measurement("m") });
    data.check().unwrap();
    let back: SpeakerData = serde_json::from_str(&serde_json::to_string(&data).unwrap()).unwrap();
    assert_eq!(back, data);
    data.measurements[0].axis.as_mut().unwrap().levels_db.pop();
    assert!(data.check().is_err());
}
