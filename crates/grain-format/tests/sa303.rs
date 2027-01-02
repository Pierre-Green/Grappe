//! Les éléments SA303 portent exactement les cotes des fiches que lit encore
//! l'application. Le noyau calcule en mm : le retour doit être le même nombre, au bit
//! près, sinon les efforts bougeraient.

use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

fn load(path: &str) -> Value {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path);
    serde_json::from_slice(&std::fs::read(&file).unwrap_or_else(|e| panic!("{path} : {e}"))).unwrap()
}

fn mm(m: f64) -> f64 {
    (m * 1e9).round() / 1e6
}

fn at(v: &Value, path: &str) -> f64 {
    v.pointer(path).and_then(Value::as_f64).unwrap_or_else(|| panic!("{path} manque"))
}

/// Un point `[x, y]` du noyau face à un point `[X, Y, Z]` de Grappe.
fn same_point(core: &Value, position: &Value) {
    assert_eq!(-mm(at(position, "/0")) + 0.0, at(core, "/0") + 0.0);
    assert_eq!(at(position, "/1"), 0.0);
    assert_eq!(mm(at(position, "/2")), at(core, "/1"));
}

fn newtons(kg: f64) -> f64 {
    (kg * 9.80665 * 1e6).round() / 1e6
}

fn interfaces<'a>(element: &'a Value, prefix: &'a str) -> Vec<&'a Value> {
    element["interfaces"].as_array().unwrap().iter().filter(|i| i["id"].as_str().unwrap().starts_with(prefix)).collect()
}

#[test]
fn the_box_has_the_dimensions_of_both_shipped_sheets() {
    let grain = load("docs/grain/sa303/sa303/element.json");
    let bottom = interfaces(&grain, "bottom")[0];
    let top = interfaces(&grain, "top")[0];
    for name in ["isophase", "cca"] {
        let sheet = load(&format!("pieces/sa303/speakers/sa303-{name}.json"));
        let mut read = BTreeSet::new();
        let mut same = |core: &str, v: &Value, path: &str, convert: fn(f64) -> f64| {
            assert_eq!(convert(at(v, path)).to_bits(), at(&sheet, core).to_bits(), "{name} {core}");
            read.insert(core.split('/').nth(1).unwrap().to_string());
        };
        let raw = |v: f64| v;
        let mpa = |v: f64| v / 1e6;
        for (core, path) in [("/depth", "/0"), ("/width", "/1"), ("/height", "/2")] {
            same(core, &grain["mechanical"]["dimensions_m"], path, mm);
        }
        same("/massKg", &grain, "/mechanical/mass_kg", raw);
        same("/totalVerticalAngle", &grain, "/mechanical/dihedral_deg", raw);
        let b = &bottom["joint_parameters"];
        same("/hinge/jointSeparation", b, "/joint_separation_m", mm);
        same("/hinge/edgePerp", b, "/front_edge_offset_m", mm);
        same("/rearFaceX", b, "/rear_face_x_m", |v| -mm(v));
        same("/crown/radius", b, "/crown/outer_radius_m", mm);
        same("/crown/delta", b, "/crown/inner_row_offset_m", mm);
        same("/crown/splay0Angle", b, "/crown/splay0_angle_deg", raw);
        same("/frameHoleSplay", b, "/frame_hole_splay_deg", raw);
        for (core, path) in [("thickness", "thickness_m"), ("length", "length_m"), ("rearEdgeOffset", "rear_edge_offset_m"), ("holeDiameter", "hole_diameter_m")] {
            same(&format!("/rearBar/{core}"), b, &format!("/rear_bar/{path}"), mm);
        }
        same("/rearBar/massKg", b, "/rear_bar/mass_kg", raw);
        same("/rearBar/yieldStrength", b, "/rear_bar/yield_strength_pa", mpa);
        same("/rearBar/ultimateStrength", b, "/rear_bar/ultimate_strength_pa", mpa);
        for (core, path) in [("latch", "latch"), ("anchor", "anchor"), ("up660", "crown_inner"), ("up680", "crown_outer")] {
            for i in 0..2 {
                same(&format!("/rearBar/holes/{core}/{i}"), b, &format!("/rear_bar/holes_m/{path}/{i}"), mm);
            }
        }
        for i in 0..sheet["rearBar"]["widthProfile"].as_array().unwrap().len() * 2 {
            let (point, axis) = (i / 2, i % 2);
            same(&format!("/rearBar/widthProfile/{point}/{axis}"), b, &format!("/rear_bar/width_profile_m/{point}/{axis}"), mm);
        }
        let t = &top["joint_parameters"];
        for hole in ["anchor", "latch"] {
            same(&format!("/{hole}/radius"), t, &format!("/{hole}/radius_m"), mm);
            same(&format!("/{hole}/angleDeg"), t, &format!("/{hole}/angle_deg"), raw);
        }
        same("/latchOffset", t, "/latch_offset_m", mm);

        same_point(&sheet["cg"], &grain["mechanical"]["cog_m"]);
        let hinge = &sheet["hinge"];
        same_point(&serde_json::json!([hinge["x"], hinge["y"]]), &top["frame"]["position_m"]);
        same_point(&serde_json::json!([hinge["x"], -hinge["y"].as_f64().unwrap()]), &bottom["frame"]["position_m"]);
        for i in [bottom, top] {
            assert_eq!(i["allowed_splay_deg"], sheet["splayGrid"]);
        }
        assert_eq!(b["crown"]["inner_row_splays_deg"], sheet["crown"]["innerSplays"]);

        // Une cote ajoutée aux fiches doit arriver ici aussi.
        read.extend(["cg", "splayGrid"].map(String::from));
        // `hardware` : voir `the_hardware_is_the_same`.
        let not_mechanical = ["id", "name", "brand", "acoustics", "attachments", "compatibleBelow", "hardware"];
        for key in sheet.as_object().unwrap().keys().filter(|k| !not_mechanical.contains(&k.as_str())) {
            assert!(read.contains(key), "{key} n'est pas dans le .grain");
        }
        let variants = grain["variants"].as_array().unwrap();
        assert!(variants.iter().any(|v| v["id"] == name && v["aliases"][0] == sheet["id"]));
    }
}

#[test]
fn the_hardware_is_the_same() {
    let hardware = &load("pieces/sa303/speakers/sa303-isophase.json")["hardware"];
    let kind = load("docs/grain/sa303/sa303/interfaces/sa303.rigging.v1.json");
    assert_eq!(mm(at(&kind, "/pins/0/diameter_m")), at(hardware, "/pin/diameter"));
    assert_eq!(at(&kind, "/pins/0/net_section_ratio"), at(hardware, "/pin/netSection"));
    assert_eq!(at(&kind, "/materials/pin/ultimate_strength_pa") / 1e6, at(hardware, "/pin/ultimate"));
    assert_eq!(at(&kind, "/materials/plate/ultimate_strength_pa") / 1e6, at(hardware, "/plate/ultimate"));
    assert_eq!(mm(at(&kind, "/sides/upper/plate_thickness_m")), at(hardware, "/plate/flankThickness"));
    assert_eq!(mm(at(&kind, "/parameters/bar_thickness_m")), at(hardware, "/plate/barThickness"));
}

#[test]
fn the_bumper_and_its_bar_have_the_shipped_holes() {
    let sheet = load("pieces/sa303/bumpers/sa303-bumper.json");
    let grain = load("docs/grain/sa303/sa303-bumper/element.json");
    assert_eq!(grain["mechanical"]["mass_kg"], sheet["cad"]["massKg"]);
    let cad = |i: usize, offset: &str| at(&sheet["cad"], &format!("/cgMm/{i}")) - at(&sheet["cad"], offset);
    assert!((-mm(at(&grain, "/mechanical/cog_m/0")) - cad(1, "/yOffsetMm")).abs() < 1e-6);
    assert!((mm(at(&grain, "/mechanical/cog_m/2")) - cad(2, "/zOffsetMm")).abs() < 1e-6);
    for i in interfaces(&grain, "speaker_") {
        let p = &i["joint_parameters"];
        for (core, path) in [
            ("/pivotBarUsableLengthMm", "/pivot_link_length_m"), ("/speakerGapMm", "/speaker_gap_m"),
            ("/pins/frontFromFrontMm", "/front_pin_from_front_m"), ("/pins/rearFromRearMm", "/rear_pin_from_rear_m"),
            ("/pins/heightFromBottomMm", "/pins_height_m"), ("/rearBars/0/topHoleAlongMm", "/rear_bars/0/top_hole_along_m"),
            ("/rearBars/0/topHoleLateralMm", "/rear_bars/0/top_hole_lateral_m"),
        ] {
            assert_eq!(mm(at(p, path)).to_bits(), at(&sheet, core).to_bits(), "{core}");
        }
        assert_eq!(p["rear_bars"].as_array().unwrap().len(), sheet["rearBars"].as_array().unwrap().len());
    }
    let links = &sheet["rigging"]["barLinkHoles"];
    let link_holes = &interfaces(&grain, "bar")[0]["joint_parameters"]["link_holes_m"];

    let bar_sheet = load("pieces/sa303/bumper-bars/sa303-bumper-bar.json");
    let bar = load("docs/grain/sa303/sa303-bumper-bar/element.json");
    assert_eq!(bar["mechanical"]["mass_kg"], bar_sheet["mass"]["massKg"]);
    same_point(&bar_sheet["mass"]["cgMm"], &bar["mechanical"]["cog_m"]);
    let pins = &interfaces(&bar, "bumper")[0]["joint_parameters"]["link_pins_m"];
    for (core, points) in [(links, link_holes), (&bar_sheet["geometry"]["linkPins"], pins)] {
        let (core, points) = (core.as_array().unwrap(), points.as_array().unwrap());
        assert_eq!(core.len(), points.len());
        core.iter().zip(points).for_each(|(c, p)| same_point(c, p));
    }
    for (element, holes, wll) in [
        (&grain, &sheet["rigging"]["shackleHoles"], at(&sheet, "/rigging/wllKg")),
        (&bar, &bar_sheet["geometry"]["pickupHoles"], at(&bar_sheet, "/geometry/wllKg")),
    ] {
        let found = interfaces(element, "shackle_");
        assert_eq!(found.len(), holes.as_array().unwrap().len());
        for (hole, i) in holes.as_array().unwrap().iter().zip(found) {
            same_point(hole, &i["frame"]["position_m"]);
            assert_eq!(at(i, "/working_load_n"), newtons(wll));
        }
    }
}
