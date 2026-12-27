//! Fabrique les dossiers des trois exemples synthétiques :
//!
//! ```text
//! cargo run -p grappe-acoustics --example synthetic -- docs/grain/exemples
//! ```
//!
//! Les ballons sont des pistons circulaires dans un écran infini, « relevés » par un
//! micro virtuel dans un air réel. Aucun de ces nombres ne décrit un matériel réel.

use glam::DVec3;
use grain_format::npy;
use grappe_acoustics::balloons::balloon::Grid;
use grappe_acoustics::balloons::virtual_mic::Ideal;
use grappe_acoustics::balloons::{Air, Atmosphere};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const AIR: Air = Air { atmosphere: Atmosphere { temperature_c: 20.0, humidity_pct: 50.0, pressure_kpa: 101.325 }, absorption: true };
const DISTANCE_M: f64 = 8.0;
const FREQUENCIES: usize = 31;
const POLAR: usize = 19;
const ROLL: usize = 12;

fn frequency(i: usize) -> f64 {
    1000.0 * 10f64.powf((i as f64 - 17.0) / 10.0)
}

const GRID: Grid = Grid { polar_start: 0.0, polar_step: 10.0, polar_count: POLAR, roll_start: 0.0, roll_step: 30.0, roll_count: ROLL };

fn balloon(position: [f64; 3], radius_m: f64) -> Vec<u8> {
    let frequencies: Vec<f64> = (0..FREQUENCIES).map(frequency).collect();
    let ideal = Ideal { position: DVec3::from_array(position), radius_m };
    npy::write_complex(&[POLAR * ROLL, FREQUENCIES], &ideal.record(&GRID, DISTANCE_M, &frequencies, &AIR))
}

struct Folder<'a>(&'a Path, &'a str);

impl Folder<'_> {
    fn bytes(&self, name: &str, bytes: Vec<u8>) {
        let file = self.0.join(self.1).join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }
    fn json(&self, name: &str, value: Value) {
        self.bytes(name, format!("{value:#}\n").into_bytes());
    }
    fn common(&self, id: &str, name: &str) {
        self.json("manifest.json", json!({
            "format": "grain", "grain_version": "0.1.0", "id": id, "name": name, "version": "0.1.0",
            "synthetic": true, "data_license": "CC0-1.0", "files": [],
        }));
        let side = json!({"holes": [{"id": "front", "position_m": [0, 0, 0], "diameter_m": 0.012}], "plate_thickness_m": 0.005, "plate_count": 2, "material": null});
        self.json("interfaces/exemple.flown.v1.json", json!({
            "grain_version": "0.1.0", "synthetic": true, "type": "exemple.flown", "type_version": 1,
            "joint_model": null, "sides": {"upper": side, "lower": side},
        }));
    }
    fn balloon(&self, name: &str, position: [f64; 3], radius_m: f64) -> Value {
        let file = format!("balloons/{name}.npy");
        self.bytes(&file, balloon(position, radius_m));
        self.bytes("balloons/frequencies.npy", npy::write_f64(&[FREQUENCIES], &(0..FREQUENCIES).map(frequency).collect::<Vec<_>>()));
        json!({
            "file": file, "context": "alone",
            "grid": {"type": "polar", "polar_start_deg": 0, "polar_step_deg": 10, "polar_count": POLAR,
                "roll_start_deg": 0, "roll_step_deg": 30, "roll_count": ROLL},
            "frequencies": {"type": "list", "file": "balloons/frequencies.npy"},
            "calibration": "absolute", "origin": "synthetic", "symmetry": "none",
        })
    }
}

fn contexts() -> Value {
    json!({"alone": {
        "distance_m": DISTANCE_M, "rotation_center_m": [0, 0, 0], "temperature_c": 20, "humidity_pct": 50,
        "pressure_pa": 101325, "removed_delay_s": DISTANCE_M / AIR.speed(), "reference_voltage_v": 1,
        "neighbours": [], "muted_drivers": "amplifier_on",
    }})
}

fn interface(id: &str, side: &str, position: [f64; 3], angles: Value, load_n: Value) -> Value {
    json!({
        "id": id, "type": "exemple.flown", "type_version": 1, "side": side,
        "frame": {"position_m": position, "orientation_wxyz": [1, 0, 0, 0]},
        "pin_diameter_m": 0.012, "allowed_splay_deg": angles, "working_load_n": load_n,
    })
}

fn main() {
    let root = std::env::args().nth(1).expect("usage : synthetic <dossier>");
    let root = Path::new(&root);
    let upright = json!([1, 0, 0, 0]);
    let limits = json!({
        "grain_version": "0.1.0", "synthetic": true, "test_signal": {"name": "exemple", "standard": null, "crest_factor_db": 12},
        "compression": [{"band_hz": [50, 500], "voltage_rms_v": [10, 20, 40], "compression_db": [0, 0.5, 2], "duration_s": 60}],
        "thermal": null, "excursion": null,
    });

    // Une enceinte : deux graves sur la même entrée, dont un derrière un passif.
    let d = Folder(root, "enceinte");
    d.common("exemple.enceinte", "Enceinte d'exemple");
    let (left, right) = ([0.0, 0.425, 0.0], [0.0, -0.425, 0.0]);
    let source = |id: &str, position: [f64; 3], input: &str, passive: Value, balloon: Value, size: f64, limits: Value| {
        json!({"id": id, "position_m": position, "orientation_wxyz": upright, "input": input, "passive": passive,
            "radiating_height_m": size, "radiating_width_m": size, "balloons": [balloon], "limits": limits})
    };
    let cutoff_hz = 250.0;
    let passive: Vec<[f32; 2]> = (0..FREQUENCIES).map(|i| frequency(i) / cutoff_hz).map(|x| [(1.0 / (1.0 + x * x)) as f32, (-x / (1.0 + x * x)) as f32]).collect();
    d.bytes("filters/lf_right_passive.npy", npy::write_complex(&[FREQUENCIES], &passive));
    d.bytes("filters/frequencies.npy", npy::write_f64(&[FREQUENCIES], &(0..FREQUENCIES).map(frequency).collect::<Vec<_>>()));
    d.json("filters/lf_right_passive.json", json!({
        "grain_version": "0.1.0", "kind": "transfer_function", "frequencies": "filters/frequencies.npy",
        "values": "filters/lf_right_passive.npy", "quantity": "terminal_voltage_over_input_voltage", "loaded": true, "origin": "synthetic",
    }));
    d.json("limits/lf.json", limits.clone());
    let none = json!({"kind": "none"});
    let cca = d.balloon("hf_cca", [0.0; 3], 0.02);
    d.json("element.json", json!({
        "grain_version": "0.1.0", "synthetic": true, "id": "exemple.enceinte", "kind": "loudspeaker", "origin_note": "Centre de la caisse",
        "mechanical": {"mass_kg": 50, "cog_m": [0, 0, 0], "dimensions_m": [0.6, 1.2, 0.5], "dihedral_deg": 0},
        "acoustic": {
            "inputs": [{"id": "lf"}, {"id": "hf"}],
            "sources": [
                source("lf_left", left, "lf", none.clone(), d.balloon("lf_left", left, 0.15), 0.3, "limits/lf.json".into()),
                source("lf_right", right, "lf", json!({"kind": "measured", "file": "filters/lf_right_passive.json"}), d.balloon("lf_right", right, 0.15), 0.3, "limits/lf.json".into()),
                source("hf", [0.0; 3], "hf", none.clone(), d.balloon("hf_isophase", [0.0; 3], 0.05), 0.1, Value::Null),
            ],
            "contexts": contexts(),
        },
        "variants": [
            {"id": "isophase"},
            {"id": "cca", "modify_sources": [{"id": "hf", "balloons": [cca]}]},
            {"id": "lf_only", "remove_sources": ["hf"], "mechanical": {"mass_kg": null, "cog_m": null}},
        ],
        "interfaces": [
            interface("top", "upper", [0.25, 0.0, 0.25], json!([0, 1, 2, 3, 4, 5, 10.5, 20]), Value::Null),
            interface("bottom", "lower", [0.25, 0.0, -0.25], json!([0, 1, 2, 3, 4, 5, 10.5, 20]), Value::Null),
        ],
    }));

    // Un renfort de grave : une seule source, pas d'interface basse.
    let d = Folder(root, "renfort-grave");
    d.common("exemple.renfort-grave", "Renfort de grave d'exemple");
    d.json("limits/lf.json", limits);
    d.json("element.json", json!({
        "grain_version": "0.1.0", "synthetic": true, "id": "exemple.renfort-grave", "kind": "loudspeaker", "origin_note": "Centre de la caisse",
        "mechanical": {"mass_kg": 70, "cog_m": [0, 0, 0], "dimensions_m": [0.8, 1.2, 0.5], "dihedral_deg": 0},
        "acoustic": {"inputs": [{"id": "lf"}], "sources": [source("lf", [0.0; 3], "lf", none, d.balloon("lf", [0.0; 3], 0.21), 0.42, "limits/lf.json".into())], "contexts": contexts()},
        "interfaces": [interface("top", "upper", [0.25, 0.0, 0.25], json!([0]), Value::Null)],
    }));

    // Un bumper : ni source ni ballon.
    let d = Folder(root, "bumper");
    d.common("exemple.bumper", "Bumper d'exemple");
    d.json("element.json", json!({
        "grain_version": "0.1.0", "synthetic": true, "id": "exemple.bumper", "kind": "bumper", "origin_note": "Centre du dessous",
        "mechanical": {"mass_kg": 40, "cog_m": [0, 0, 0.05]},
        "interfaces": [interface("bottom", "lower", [0.25, 0.0, 0.0], json!([0]), json!(10000))],
    }));
}
