//! Un ballon fabriqué, écrit en `.grain` puis relu, doit rendre ce qu'il décrit : le modèle
//! des fiches, à toute distance d'écoute, et la réponse dans l'axe quand elle est mesurée.

mod common;

use glam::{DQuat, DVec3};
use grappe_acoustics::balloons::generate::{AxisResponse, Recipe};
use grappe_acoustics::balloons::Complex;
use grappe_acoustics::model::Model;
use grappe_acoustics::source::{band_response, Balloons, Mouth, Pattern, PlacedSource, Radiator};
use grappe_acoustics::Directivity;
use grappe_loudspeaker::AxisCurve;

const SPEED: f64 = 343.2;
const FRONT: DVec3 = DVec3::new(0.35, 0.0, 0.0);
const CENTER: DVec3 = DVec3::new(1.0, 2.0, 5.0);

fn recipe(pattern: Pattern, band_hz: Option<[f64; 2]>) -> Recipe<'static> {
    Recipe { id: "Essai 1", name: "Essai", pattern, band_hz, front: FRONT, measured: None, low: None, axis: None, synthetic: false }
}

fn guide(radius_m: Option<f64>) -> Pattern {
    Pattern::Guide(Mouth { height_m: 0.485, radius_m, half_coverage_deg: 45.0, omni_below_hz: Some(400.0) })
}

/// Piquée de 10° et tournée de 30°.
fn turn() -> DQuat {
    DQuat::from_rotation_z(30f64.to_radians()) * DQuat::from_rotation_y(10f64.to_radians())
}

fn placed<'a>(r: &Recipe, balloons: &'a Balloons) -> PlacedSource<'a> {
    PlacedSource {
        origin: CENTER + turn() * FRONT, center: CENTER, forward: turn() * DVec3::X, up: turn() * DVec3::Z, balloons,
        pattern: r.pattern, gain: -0.5, delay_s: 0.002, band_hz: r.band_hz,
    }
}

/// Plus grand écart avec le modèle exact, phase comprise, rapporté au niveau dans l'axe.
fn worst_gap(r: &Recipe, distance: f64, angles_deg: &[[f64; 2]], frequencies: &[f64]) -> f64 {
    let balloons = common::made(r);
    let made = balloons.main();
    assert!(made.is_generated() && made.is_whole() && !made.is_synthetic());
    let mut worst = 0.0f64;
    for &f in frequencies {
        let radiator = Radiator::new(placed(r, &balloons), f, SPEED, 0.001);
        let model = Model::new(r.pattern, r.band_hz, f, SPEED);
        let toward = |[h, v]: [f64; 2]| DQuat::from_rotation_z(h.to_radians()) * DQuat::from_rotation_y(-v.to_radians()) * DVec3::X * distance;
        // Gain, retard et absorption, tels que `placed` les demande.
        let received = Complex::from_polar(0.5 * (-0.001 * distance / 8.685_889_638).exp(), std::f64::consts::PI - std::f64::consts::TAU * f * 0.002);
        let exact = |a| { let p = model.pressure(toward(a)); Complex::new(p.re, p.im) * received };
        let axis = exact([0.0, 0.0]).norm();
        for a in angles_deg {
            let p = radiator.pressure(CENTER + turn() * (FRONT + toward(*a)));
            worst = worst.max((Complex::new(p.re, p.im) - exact(*a)).norm() / axis);
        }
    }
    worst
}

const AROUND: [[f64; 2]; 8] = [[0.0, 0.0], [12.0, 0.0], [-33.0, 7.0], [47.0, -20.0], [90.0, 0.0], [130.0, 15.0], [180.0, 0.0], [0.0, 60.0]];

#[test]
fn a_sub_radiates_the_same_all_around() {
    let r = recipe(Pattern::Omni, Some([30.0, 100.0]));
    let gap = worst_gap(&r, 4.0, &AROUND, &[21.0, 30.0, 44.0, 63.0, 100.0, 160.0]);
    assert!(gap < 0.003, "{gap}");
}

#[test]
fn a_point_source_keeps_its_coverage() {
    let r = recipe(Pattern::Cone { half_horizontal_deg: 45.0, half_vertical_deg: 30.0 }, Some([60.0, 18_000.0]));
    let gap = worst_gap(&r, 5.0, &AROUND, &[70.0, 200.0, 900.0, 3000.0, 9000.0]);
    assert!(gap < 0.02, "{gap}");
}

/// De près, un seul ballon se tromperait de 9 dB : c'est tout l'intérêt des tranches.
#[test]
fn a_tall_guide_is_right_even_close() {
    let near: Vec<[f64; 2]> = (-12..=12).flat_map(|v| [[0.0, f64::from(v)], [30.0, f64::from(v)]]).collect();
    for radius in [None, Some(1.9)] {
        let r = recipe(guide(radius), Some([60.0, f64::INFINITY]));
        for (distance, accepted) in [(3.0, 0.05), (30.0, 0.03)] {
            let gap = worst_gap(&r, distance, &near, &[80.0, 300.0, 400.0, 700.0, 2000.0, 5000.0, 10_000.0, 16_000.0]);
            assert!(gap < accepted, "rayon {radius:?}, à {distance} m : {gap}");
        }
    }
}

#[test]
fn the_measured_axis_is_given_back() {
    // Un creux d'un facteur deux à 2 kHz, et une phase qui tourne.
    let wanted = |f: f64| {
        let dip = 1.0 - 0.5 * (-(f / 2000.0).log2().powi(2) * 4.0).exp();
        Complex::from_polar(3.0 * dip, -(f / 500.0).ln())
    };
    let hz: Vec<f64> = (0..400).map(|i| 50.0 * 2f64.powf(f64::from(i) / 48.0)).collect();
    let axis = AxisResponse::new(hz.clone(), hz.iter().map(|f| wanted(*f)).collect(), Some([5000.0, 12_000.0])).unwrap();
    for pattern in [guide(Some(1.9)), Pattern::Omni] {
        let r = Recipe { axis: Some(&axis), ..recipe(pattern, Some([60.0, f64::INFINITY])) };
        let balloons = common::made(&r);
        let distance = 2000.0;
        let at = |f: f64| {
            let source = PlacedSource { gain: 1.0, delay_s: 0.0, ..placed(&r, &balloons) };
            let p = Radiator::new(source, f, SPEED, 0.0).pressure(CENTER + turn() * (FRONT + DVec3::X * distance));
            Complex::new(p.re, p.im) * Complex::from_polar(distance, std::f64::consts::TAU * f * distance / SPEED)
        };
        let scale = at(8000.0).norm() / wanted(8000.0).norm();
        // La bande utile de la mesure est ramenée à 0 dB.
        assert!((at(8000.0).norm() - 1.0).abs() < 0.03, "{}", at(8000.0));
        for f in [100.0, 400.0, 1000.0, 2000.0, 4000.0] {
            let ratio = at(f) / (wanted(f) * scale);
            assert!((ratio.norm() - 1.0).abs() < 0.02, "{f} Hz : {ratio}");
        }
        // Hors de la mesure, la bande de la fiche la prolonge, sans marche : −6 dB à 60 Hz.
        assert!(balloons.main().band_hz()[0] < 20.0, "{:?}", balloons.main().band_hz());
        assert!((at(49.0).norm() / at(51.0).norm()).log10().abs() * 20.0 < 1.0);
        let sheet = |f: f64| { let c = band_response([60.0, f64::INFINITY], f); c.norm_sqr().sqrt() };
        assert!((at(25.0).norm() / at(50.0).norm() / (sheet(25.0) / sheet(50.0)) - 1.0).abs() < 0.03);
    }
}

/// De près, un guide courbé de 0,5 m perd dans l'axe ce qu'il a de loin : 5 dB à 16 kHz et 3 m.
/// Un relevé pris là doit donner le même ballon que la fiche dont il sort.
#[test]
fn an_axis_measured_close_is_brought_to_far() {
    let (pattern, band_hz) = (guide(Some(1.9)), Some([60.0, f64::INFINITY]));
    let hz: Vec<f64> = (0..=380).map(|i| 80.0 * 2f64.powf(f64::from(i) / 48.0)).collect();
    let near: Vec<Complex> = hz.iter().map(|f| {
        let p = Model::new(pattern, band_hz, *f, SPEED).pressure(DVec3::X * 3.0);
        Complex::new(p.re, p.im) * Complex::from_polar(3.0, std::f64::consts::TAU * f * 3.0 / SPEED)
    }).collect();
    for phase in [true, false] {
        let curve = AxisCurve {
            frequencies_hz: hz.clone(), levels_db: near.iter().map(|z| 20.0 * z.norm().log10()).collect(),
            phases_deg: phase.then(|| near.iter().map(|z| z.arg().to_degrees()).collect()), distance_m: 3.0,
        };
        let axis = AxisResponse::measured(&curve, false, pattern, band_hz).unwrap();
        let r = Recipe { axis: Some(&axis), ..recipe(pattern, band_hz) };
        let balloons = common::made(&r);
        let at = |f: f64| {
            let source = PlacedSource { gain: 1.0, delay_s: 0.0, ..placed(&r, &balloons) };
            let p = Radiator::new(source, f, SPEED, 0.0).pressure(CENTER + turn() * (FRONT + DVec3::X * 2000.0));
            Complex::new(p.re, p.im)
        };
        let wanted = |f: f64| { let p = Model::new(pattern, band_hz, f, SPEED).pressure(DVec3::X * 2000.0); Complex::new(p.re, p.im) };
        // Le niveau moyen est ramené à 0 dB : seule la forme se compare.
        let scale = at(1000.0) / wanted(1000.0);
        for f in [100.0, 500.0, 4000.0, 10_000.0, 16_000.0] {
            let ratio = at(f) / wanted(f) / scale;
            assert!((ratio - 1.0).norm() < 0.03, "phase {phase}, {f} Hz : {ratio}");
        }
        assert!(balloons.main().notes().iter().any(|n| n.contains(if phase { "phase comprise" } else { "phase d'après la fiche" })));
    }
}

#[test]
fn a_file_is_light_repeatable_and_says_what_it_supposes() {
    let r = recipe(guide(None), Some([60.0, f64::INFINITY]));
    let bytes = r.grain().unwrap();
    assert_eq!(bytes, r.grain().unwrap());
    assert!(bytes.len() < 5_000_000, "{}", bytes.len());
    let notes = Directivity::read(&bytes).unwrap().notes().join("\n");
    for expected in ["485 mm", "en 8 tranches", "omnidirectionnels sous 400 Hz", "horizontale supposée", "supposée plate"] {
        assert!(notes.contains(expected), "« {expected} » manque :\n{notes}");
    }
}

#[test]
fn a_bad_axis_response_is_refused() {
    let one = Complex::new(1.0, 0.0);
    assert!(AxisResponse::new(vec![100.0], vec![one], None).is_err());
    assert!(AxisResponse::new(vec![200.0, 100.0], vec![one; 2], None).is_err());
    assert!(AxisResponse::new(vec![100.0, 200.0], vec![one, one * 0.0], None).is_err());
    assert!(AxisResponse::new(vec![100.0, 200.0], vec![one; 2], Some([1000.0, 2000.0])).is_err());
}
