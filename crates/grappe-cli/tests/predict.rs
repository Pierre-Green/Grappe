//! De bout en bout : un dossier, un `.grain`, une scène, un CSV, face à la solution exacte.

use glam::{DQuat, DVec3};
use grappe_acoustics::balloons::virtual_mic::{piston, Ideal};
use grappe_acoustics::balloons::{Air, Atmosphere, Complex};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const AIR: Air = Air { atmosphere: Atmosphere { temperature_c: 12.0, humidity_pct: 70.0, pressure_kpa: 100.0 }, absorption: true };

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn prepared(name: &str) -> Temp {
    let dir = std::env::temp_dir().join(format!("grappe-predict-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/grain/exemples/enceinte");
    grain_format::pack(&source, &dir.join("e.grain")).unwrap();
    Temp(dir)
}

fn scene() -> Value {
    let inputs = json!({"lf": {"voltage_v": 10}, "hf": {"voltage_v": 2, "gain_db": -3, "delay_s": 0.0005, "inverted": true}});
    // Deux boîtes, la seconde piquée de 10° et déplacée.
    let half = 5f64.to_radians();
    let element = |id: &str, position: [f64; 3], q: [f64; 4]| json!({"id": id, "grain": "e.grain", "variant": "isophase",
        "position_m": position, "orientation_wxyz": q, "inputs": inputs});
    json!({
        "atmosphere": {"temperature_c": 12, "humidity_pct": 70, "pressure_pa": 100000},
        "frequencies": {"per_octave": 3, "from_hz": 25, "to_hz": 1000},
        "elements": [element("a", [0.0, 0.0, 6.0], [1.0, 0.0, 0.0, 0.0]), element("b", [-0.04, 0.0, 5.4], [half.cos(), 0.0, half.sin(), 0.0])],
        "points": [{"id": "fosse", "position_m": [8, 1, 1.7]}, {"id": "régie, haut", "position_m": [35, -6, 4]}],
    })
}

fn run(dir: &Temp, scene: &Value) -> Result<grappe_cli::Prediction, String> {
    let path = dir.0.join("scene.json");
    fs::write(&path, scene.to_string()).unwrap();
    grappe_cli::predict(&path)
}

#[test]
fn a_scene_matches_the_exact_sum() {
    let dir = prepared("exact");
    let result = run(&dir, &scene()).unwrap();
    let boxes = [(DVec3::new(0.0, 0.0, 6.0), DQuat::IDENTITY), (DVec3::new(-0.04, 0.0, 5.4), DQuat::from_rotation_y(10f64.to_radians()))];
    let points = [DVec3::new(8.0, 1.0, 1.7), DVec3::new(35.0, -6.0, 4.0)];
    let mut lines = result.csv.lines();
    assert_eq!(lines.next().unwrap(), "point,x_m,y_m,z_m,frequency_hz,level_db_spl,phase_deg,pressure_re_pa,pressure_im_pa,far_field");
    let mut count = 0;
    for point in points {
        for i in -16..=0 {
            let f = 1000.0 * 10f64.powf(i as f64 / 10.0);
            let w = std::f64::consts::TAU * f;
            let exact: Complex = boxes.iter().map(|(at, turn)| {
                let seen = turn.inverse() * (point - at);
                // Le trajet se fait dans l'air de la salle, mais le ballon garde la directivité
                // de l'air où il a été relevé (20 °C) : le moteur ne la transpose pas.
                let p = |y, radius_m| {
                    let source = Ideal { position: DVec3::new(0.0, y, 0.0), radius_m: 0.0 };
                    let path = seen - source.position;
                    let off_axis = path.y.hypot(path.z) / path.length();
                    source.pressure(seen, f, &AIR) * piston(w / Atmosphere { temperature_c: 20.0, ..AIR.atmosphere }.speed_of_sound() * radius_m * off_axis)
                };
                // Le grave droit passe par un filtre du premier ordre à 250 Hz.
                let passive = 1.0 / Complex::new(1.0, f / 250.0);
                let high = Complex::from_polar(-2.0 * 10f64.powf(-0.15), -w * 0.0005);
                10.0 * (p(0.425, 0.15) + passive * p(-0.425, 0.15)) + high * p(0.0, 0.05)
            }).sum();
            // Depuis la fin : un nom peut contenir une virgule.
            let cells: Vec<&str> = lines.next().unwrap().rsplit(',').collect();
            let found = Complex::new(cells[2].parse().unwrap(), cells[1].parse().unwrap());
            let ratio = found / exact;
            assert!(20.0 * ratio.norm().log10().abs() < 0.005 && ratio.arg().to_degrees().abs() < 0.05, "{f:.0} Hz : {ratio}");
            let level: f64 = cells[4].parse().unwrap();
            assert!((level - 20.0 * (exact.norm() / 20e-6).log10()).abs() < 0.005);
            assert_eq!(cells[0], "yes");
            count += 1;
        }
    }
    assert_eq!((count, lines.next()), (34, None));
    assert!(result.csv.contains("\"régie, haut\",35,-6,4,"));
    let r = &result.report;
    assert_eq!((&r["synthetic"], &r["absolute_level"], &r["unknown_values"]), (&json!(true), &json!(true), &json!(0)));
    assert_eq!(r["elements"][0]["content_sha256"].as_str().unwrap().len(), 64);
}

#[test]
fn outside_the_data_cells_are_empty() {
    let dir = prepared("vide");
    let mut s = scene();
    s["frequencies"] = json!([10, 1000]);
    let result = run(&dir, &s).unwrap();
    assert!(result.csv.lines().nth(1).unwrap().ends_with(",10.000,,,,,yes"));
    assert_eq!(result.report["unknown_values"], 2);
}

#[test]
fn an_incomplete_scene_is_refused() {
    let dir = prepared("refus");
    let refused = |change: &dyn Fn(&mut Value)| {
        let mut s = scene();
        change(&mut s);
        run(&dir, &s).err().expect("aurait dû être refusée")
    };
    assert!(refused(&|s| s["elements"][0]["variant"] = Value::Null).contains("isophase, cca, lf_only"));
    assert!(refused(&|s| { s["elements"][0]["inputs"].as_object_mut().unwrap().remove("hf"); }).contains("entrée hf sans réglage"));
    assert!(refused(&|s| s["elements"][0]["inputs"]["mf"] = json!({"voltage_v": 1})).contains("mf"));
    assert!(refused(&|s| s["elements"][1]["orientation_wxyz"] = json!([1, 0, 1, 0])).contains("normalisé"));
    assert!(refused(&|s| s["elements"][0]["gain"] = json!(3)).contains("gain"));
    assert!(refused(&|s| { s["atmosphere"].as_object_mut().unwrap().remove("temperature_c"); }).contains("temperature_c"));
    assert!(refused(&|s| s["elements"][0]["grain"] = json!("absent.grain")).contains("absent.grain"));
}
