//! Des ballons dans les cartes : une enceinte dont on connaît la solution exacte, relevée par
//! un micro virtuel, écrite en `.grain`, puis relue par le chemin de l'application.

mod common;

use glam::{DQuat, DVec3};
use grain_format::{npy, Grain};
use grappe_acoustics::balloons::balloon::Grid;
use grappe_acoustics::balloons::generate::Recipe;
use grappe_acoustics::balloons::virtual_mic::Ideal;
use grappe_acoustics::balloons::{Air, Atmosphere, Complex};
use grappe_acoustics::source::{Balloons, Mouth, Pattern, PlacedSource, Radiator};
use grappe_acoustics::Directivity;
use serde_json::{json, Value};
use std::f64::consts::TAU;
use std::fs;
use std::path::Path;
use std::sync::Arc;

const AIR: Air = Air { atmosphere: Atmosphere { temperature_c: 20.0, humidity_pct: 50.0, pressure_kpa: 101.325 }, absorption: false };
const DISTANCE_M: f64 = 8.0;
/// Deux pistons dans la même caisse, l'un décentré.
const SOURCES: [Ideal; 2] = [
    Ideal { position: DVec3::new(0.1, 0.25, 0.0), radius_m: 0.1 },
    Ideal { position: DVec3::new(0.1, -0.2, 0.1), radius_m: 0.05 },
];

fn frequencies() -> Vec<f64> {
    (0..=40).map(|i| 100.0 * 10f64.powf(i as f64 / 20.0)).collect()
}

/// Un relevé de 100 Hz à 10 kHz. `polar_count` : jusqu'où il va, par pas de 5°.
fn recorded(name: &str, polar_count: usize) -> Result<Directivity, String> {
    let dir = std::env::temp_dir().join(format!("grappe-ballons-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("e/balloons")).unwrap();
    let write = |file: &str, bytes: Vec<u8>| fs::write(dir.join("e").join(file), bytes).unwrap();
    let text = |v: Value| v.to_string().into_bytes();
    let grid = Grid { polar_count, ..Grid::full(5.0) };
    let hz = frequencies();
    // Le micro virtuel sans absorption, donc un air qui n'en a pas : champ lointain exclu.
    let air = Air { absorption: true, ..AIR };
    write("balloons/f.npy", npy::write_f64(&[hz.len()], &hz));
    let sources: Vec<Value> = SOURCES.iter().enumerate().map(|(i, s)| {
        let file = format!("balloons/{i}.npy");
        write(&file, npy::write_complex(&[polar_count * grid.roll_count, hz.len()], &s.record(&grid, DISTANCE_M, &hz, &air)));
        json!({
            "id": format!("s{i}"), "position_m": s.position.to_array(), "orientation_wxyz": [1, 0, 0, 0], "input": "in",
            "passive": {"kind": "none"}, "radiating_height_m": 0.1, "radiating_width_m": 0.1, "limits": null,
            "balloons": [{
                "file": file, "context": "alone", "calibration": "absolute", "origin": "synthetic", "symmetry": "none",
                "frequencies": {"type": "list", "file": "balloons/f.npy"},
                "grid": {"type": "polar", "polar_start_deg": 0, "polar_step_deg": 5, "polar_count": polar_count,
                    "roll_start_deg": 0, "roll_step_deg": 5, "roll_count": grid.roll_count},
            }],
        })
    }).collect();
    write("manifest.json", text(json!({"format": "grain", "grain_version": "0.1.0", "id": "essai", "name": "Essai",
        "version": "0.1.0", "synthetic": true, "data_license": "CC0-1.0", "files": []})));
    write("element.json", text(json!({
        "grain_version": "0.1.0", "synthetic": true, "id": "essai", "kind": "loudspeaker", "origin_note": "Centre de la caisse",
        "acoustic": {"inputs": [{"id": "in"}], "sources": sources, "contexts": {"alone": {
            "distance_m": DISTANCE_M, "rotation_center_m": [0, 0, 0], "temperature_c": 20, "humidity_pct": 50, "pressure_pa": 101325,
            "removed_delay_s": DISTANCE_M / AIR.speed(), "reference_voltage_v": 1, "neighbours": [], "muted_drivers": "amplifier_on"}}},
    })));
    let packed = grain_format::pack(&dir.join("e"), &dir.join("e.grain")).map(drop);
    let loaded = packed.and_then(|()| load(&dir.join("e.grain"), None));
    fs::remove_dir_all(&dir).unwrap();
    loaded
}

fn load(path: &Path, variant: Option<&str>) -> Result<Directivity, String> {
    Directivity::load(&mut Grain::open(fs::File::open(path).unwrap())?, variant)
}

fn mouth() -> Pattern {
    Pattern::Guide(Mouth { height_m: 0.4, radius_m: None, half_coverage_deg: 45.0, omni_below_hz: Some(400.0) })
}

/// Le ballon importé, devant celui de la fiche. L'origine de ce dernier est au centre de la
/// caisse, sa face avant à 30 cm.
fn balloons(imported: Option<&Directivity>) -> Balloons {
    let made = common::made(&Recipe { front: DVec3::X * 0.3, ..common::recipe(mouth(), None, None) });
    Balloons { imported: imported.cloned().map(Arc::new), ..made }
}

/// Une caisse piquée de 20° et tournée de 30°, son centre en (1, 2, 5).
fn placed(balloons: &Balloons) -> (PlacedSource<'_>, DQuat) {
    let turn = DQuat::from_rotation_z(30f64.to_radians()) * DQuat::from_rotation_y(20f64.to_radians());
    let center = DVec3::new(1.0, 2.0, 5.0);
    let source = PlacedSource {
        origin: center + turn * DVec3::X * 0.3,
        center,
        forward: turn * DVec3::X,
        up: turn * DVec3::Z,
        balloons,
        pattern: mouth(),
        gain: -0.5,
        delay_s: 0.002,
        band_hz: None,
    };
    (source, turn)
}

fn pressure(source: PlacedSource, f: f64, point: DVec3) -> Complex {
    let p = Radiator::new(source, f, AIR.speed(), 0.0).pressure(point);
    Complex::new(p.re, p.im)
}

/// La solution exacte, dans la convention des cartes.
fn exact(f: f64, local: DVec3) -> Complex {
    let sum = |p: DVec3| SOURCES.iter().map(|s| s.pressure(p, f, &AIR)).sum::<Complex>();
    let far = 1e5;
    let axis = sum(DVec3::X * far).norm() * far;
    sum(local) / axis * Complex::from_polar(-0.5, 0.0) * Complex::from_polar(1.0, -TAU * f * 0.002)
}

#[test]
fn a_placed_box_radiates_what_was_recorded() {
    let directivity = recorded("exact", 37).unwrap();
    assert!(directivity.is_whole() && directivity.is_synthetic());
    let balloons = balloons(Some(&directivity));
    let (source, turn) = placed(&balloons);
    let center = DVec3::new(1.0, 2.0, 5.0);
    for f in [110.0, 250.0, 700.0, 1234.0, 2000.0] {
        for local in [DVec3::new(20.0, 0.0, 0.0), DVec3::new(15.0, 9.0, -4.0), DVec3::new(3.0, -2.0, 1.0), DVec3::new(-10.0, 4.0, 2.0)] {
            let (got, want) = (pressure(source, f, center + turn * local), exact(f, local));
            let gap = (got - want).norm() / exact(f, DVec3::X * local.length()).norm();
            assert!(gap < 0.01, "{f} Hz, {local} : {got} au lieu de {want}, écart {gap}");
        }
    }
}

#[test]
fn the_axis_is_flat_and_the_sheet_still_cuts_the_band() {
    let directivity = recorded("axe", 37).unwrap();
    let balloons = balloons(Some(&directivity));
    let (source, turn) = placed(&balloons);
    let at = DVec3::new(1.0, 2.0, 5.0) + turn * DVec3::X * 200.0;
    for f in [120.0, 900.0, 3000.0, 6000.0] {
        let level = pressure(source, f, at).norm() * 200.0;
        assert!((level - 0.5).abs() < 0.005, "{f} Hz : {level}");
    }
    let cut = PlacedSource { band_hz: Some([300.0, f64::INFINITY]), ..source };
    let loss = 20.0 * (pressure(cut, 300.0, at).norm() / pressure(source, 300.0, at).norm()).log10();
    assert!((loss + 6.02).abs() < 0.01, "{loss}");
}

#[test]
fn what_is_not_recorded_comes_from_the_made_balloon() {
    // Jusqu'à 90° seulement.
    let directivity = recorded("partiel", 19).unwrap();
    assert!(!directivity.is_whole());
    let [with, without] = [balloons(Some(&directivity)), balloons(None)];
    let ((with, turn), (without, _)) = (placed(&with), placed(&without));
    let center = DVec3::new(1.0, 2.0, 5.0);
    let same = |f: f64, local: DVec3| pressure(with, f, center + turn * local) == pressure(without, f, center + turn * local);
    assert!(same(1000.0, DVec3::new(-10.0, 1.0, 0.0)), "derrière, rien n'est relevé");
    assert!(same(60.0, DVec3::X * 10.0) && same(15_000.0, DVec3::X * 10.0), "hors bande");
    assert!(!same(1000.0, DVec3::new(10.0, 3.0, 0.0)));
}

/// Les IIR du timbre sont sur l'entrée de l'enceinte : ils tournent toutes ses voies ensemble.
#[test]
fn a_timbre_filter_turns_the_whole_cabinet() {
    let directivity = recorded("grave", 37).unwrap();
    let balloons = balloons(Some(&directivity));
    let (source, turn) = placed(&balloons);
    let at = DVec3::new(1.0, 2.0, 5.0) + turn * DVec3::X * 20.0;
    let turned = |f: f64| {
        let mut r = Radiator::new(source, f, AIR.speed(), 0.0);
        let before = r.pressure(at);
        r.turn(grappe_acoustics::source::Complex { re: 0.0, im: 1.0 });
        r.pressure(at).over(before)
    };
    for f in [110.0, 5000.0] {
        let phase = turned(f);
        assert!(phase.re.abs() < 1e-9 && (phase.im - 1.0).abs() < 1e-9, "{f} Hz : {phase:?}");
    }
}
