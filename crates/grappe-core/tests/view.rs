//! Une enceinte en 3D : sa fiche et son dossier réunis.

use glam::DVec3;
use grappe_core::cabinet::CabinetModel;
use grappe_core::speaker::SpeakerModel;
use grappe_core::view::{SpeakerKind, Subject};
use serde_json::json;

fn isophase() -> SpeakerModel {
    serde_json::from_str(include_str!("../../../src-tauri/assets/speakers/sa303-isophase.json")).unwrap()
}

fn near(a: DVec3, b: [f64; 3]) {
    assert!((a - DVec3::from(b)).length() < 1e-6, "{a} pour {b:?}");
}

#[test]
fn the_speaker_sheet_becomes_a_3d_view() {
    let model = isophase();
    let subject = Subject::Speaker(&model);
    let data = subject.new_data();
    data.check().unwrap();
    let v = subject.view(&data);
    assert_eq!(v.kind, SpeakerKind::LineSource);
    // Avant vers +x, haut vers +z : le CG est un peu en arrière et au-dessus.
    near(v.centre_of_gravity_mm.unwrap(), [-10.84, 0.0, 11.91]);
    near(v.corners_mm[0], [350.0, 600.0, 275.0]);
    near(v.origins[0].position_mm, [350.0, 0.0, 0.0]);
    near(v.rigging[0].positions_mm[1], [338.433, -600.0, 257.127]);
    // Deux charnières, ancrage, verrou, et un trou par angle.
    assert_eq!(v.rigging.len(), 4 + model.mechanical.splay_grid.len());
}

#[test]
fn a_cabinet_has_a_body_but_no_rigging() {
    let sub: CabinetModel = serde_json::from_value(json!({
        "id": "sub", "name": "sub", "kind": "subwoofer", "width": 1000.0, "height": 600.0, "depth": 800.0,
        "massKg": 80.0, "bandHz": [30.0, 100.0], "coverageHorizontalDeg": 360.0, "coverageVerticalDeg": 360.0
    }))
    .unwrap();
    let subject = Subject::Cabinet(&sub);
    let v = subject.view(&subject.new_data());
    near(v.corners_mm[6], [-400.0, -500.0, -300.0]);
    assert!(v.rigging.is_empty() && v.centre_of_gravity_mm.is_none());
}

/// Une origine tournée emporte son repère.
#[test]
fn a_turned_origin_carries_its_axes() {
    let model = isophase();
    let subject = Subject::Speaker(&model);
    let mut data = subject.new_data();
    data.origins[0].azimuth_deg = 90.0;
    let v = subject.view(&data);
    near(v.origins[0].axes[0], [0.0, 1.0, 0.0]);
    near(v.origins[0].axes[1], [-1.0, 0.0, 0.0]);
    near(v.origins[0].axes[2], [0.0, 0.0, 1.0]);
}
