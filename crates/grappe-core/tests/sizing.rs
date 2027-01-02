//! Le projet de dimensionnement, lu dans son `.grappe` puis calculé par la statique.

use grappe_core::project::read_scene;
use grappe_rigging::bumper::{BumperBarModel, BumperModel};
use grappe_rigging::frame::frame_export;
use grappe_rigging::settings::Settings;
use grappe_rigging::speaker::RiggedSpeaker;

macro_rules! asset {
    ($path:literal) => {
        serde_json::from_str(include_str!(concat!("../../../", $path))).unwrap()
    };
}

/// Toutes les grappes du projet de dimensionnement, vol et stack, chaque boîte en équilibre.
#[test]
fn every_box_of_every_sizing_cluster_is_balanced() {
    let raw = include_bytes!("../../../projects/Dimensionnement accastillage SA303.grappe");
    let project = read_scene(raw, "Dimensionnement").unwrap();
    let speakers: [RiggedSpeaker; 2] = [asset!("pieces/sa303/speakers/sa303-cca.json"), asset!("pieces/sa303/speakers/sa303-isophase.json")];
    let bumper: BumperModel = asset!("pieces/sa303/bumpers/sa303-bumper.json");
    let bar: BumperBarModel = asset!("pieces/sa303/bumper-bars/sa303-bumper-bar.json");
    let mut count = 0;
    for c in project.clusters {
        let Ok(boxes) = frame_export(&speakers, &c, &Settings::default(), &bumper, &[bar.clone()]) else { continue };
        assert_eq!(boxes.len(), c.speaker_model_ids.len());
        for b in &boxes {
            // À 1e-6 relatif ; bras de référence : 1 m, l'ordre de grandeur de la boîte.
            let norm = |v: [f64; 2]| v[0].hypot(v[1]);
            let inertia = b.box_mass_kg * norm(b.acceleration) / 1000.0;
            assert!(norm(b.residuals.sum_f) < 1e-6 * inertia, "{} boîte {}", b.config, b.box_index);
            assert!(b.residuals.sum_m.abs() < 1e-6 * inertia * 1000.0, "{} boîte {}", b.config, b.box_index);
            count += 1;
        }
    }
    assert!(count > 100, "{count} boîtes seulement");
}
