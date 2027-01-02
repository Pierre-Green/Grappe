//! Des grappes calculées par la statique, posées dans la salle, et leurs cartes.

mod common;

use glam::DVec3;
use grappe_core::shape::{Shape, ShapeLibrary};
use grappe_acoustics::Material;
use grappe_acoustics::air::Atmosphere;
use grappe_acoustics::scene::{Surface, SurfaceRole};
use grappe_acoustics::{point_response, BalloonLibrary, BandSelection};
use grappe_core::prediction::{predict, resolve, PredictionContext};
use grappe_core::scene::{PlacedArray, Scene};
use grappe_rigging::bumper::{BumperBarModel, BumperModel};
use grappe_rigging::cluster::Cluster;
use grappe_rigging::settings::Settings;
use grappe_core::speaker::SpeakerModel;

fn asset<T: serde::de::DeserializeOwned>(raw: &str) -> T {
    serde_json::from_str(raw).expect("asset lisible")
}

struct Catalog {
    speakers: Vec<SpeakerModel>,
    bumpers: Vec<BumperModel>,
    bars: Vec<BumperBarModel>,
    clusters: Vec<Cluster>,
    settings: Settings,
    balloons: BalloonLibrary,
    materials: Vec<Material>,
    shapes: ShapeLibrary,
}

impl Catalog {
    /// Six isophases, assiette imposée à 0°, splays 0 à 3°.
    fn new() -> Self {
        let cluster: Cluster = serde_json::from_value(serde_json::json!({
            "id": "c", "name": "essai",
            "speakerModelIds": (vec!["sa303-isophase"; 6]),
            "compartment": "stacked",
            "joints": [
                { "splay": 0.0 }, { "splay": 1.0 }, { "splay": 1.0 }, { "splay": 2.0 }, { "splay": 3.0 }
            ],
            "imposedTilt": 7.0, "pullBackAngle": null, "pullBackEnabled": false,
            "manualPullBackTensionN": null,
            "rigging": { "support": "auto", "points": 1, "barMountIndex": null },
            "bumperModelId": "sa303-bumper", "bumperHeight": 3000.0
        }))
        .expect("grappe lisible");
        let speakers: Vec<SpeakerModel> = vec![
            asset(include_str!("../../../pieces/sa303/speakers/sa303-isophase.json")),
            asset(include_str!("../../../pieces/sa303/speakers/sa303-cca.json")),
        ];
        Self {
            balloons: common::balloons(&speakers, &[]),
            speakers,
            bumpers: vec![asset(include_str!("../../../pieces/sa303/bumpers/sa303-bumper.json"))],
            bars: vec![asset(include_str!(
                "../../../pieces/sa303/bumper-bars/sa303-bumper-bar.json"
            ))],
            clusters: vec![cluster],
            settings: Settings::default(),
            materials: vec![asset(include_str!("../../../src-tauri/assets/materials/beton.json"))],
            shapes: ShapeLibrary::default(),
        }
    }
    fn ctx(&self) -> PredictionContext<'_> {
        PredictionContext {
            clusters: &self.clusters,
            speakers: &self.speakers,
            bumpers: &self.bumpers,
            bumper_bars: &self.bars,
            settings: &self.settings,
            targets: &[],
            cabinets: &[],
            balloons: &self.balloons,
            materials: &self.materials,
            shapes: &self.shapes,
            waves: None,
        }
    }
}

fn array(id: &str, y: f64) -> PlacedArray {
    PlacedArray {
        id: id.into(), name: id.into(), cluster_id: "c".into(),
        x: 0.0, y, bumper_height: None, azimuth_deg: 0.0, gain_db: 0.0, matrix: Default::default(), delay_ms: 0.0, inverted: false, enabled: true,
    }
}

fn floor() -> Surface {
    Surface {
        id: "sol".into(), name: "Parterre".into(), role: SurfaceRole::Audience,
        x: 5.0, y: 0.0, z: 0.0, azimuth_deg: 0.0, incline_deg: 0.0,
        length: 40.0, front_width: 20.0, rear_width: 30.0, ear_height: 1.7, enabled: true, max_relative_db: None, target_levels_dba: None,
    }
}

fn scene(arrays: Vec<PlacedArray>) -> Scene {
    Scene {
        ground_material_id: None, waves: false,
        clusters: vec![],
        equipment: Default::default(),
        layers: Vec::new(),
        mics: Vec::new(),
        scenery: Vec::new(),
        id: "s".into(), name: "s".into(), atmosphere: Atmosphere::default(), phase: Default::default(),
        arrays, cabinets: vec![], surfaces: vec![floor()], autofilter: Default::default(), target: None,
    }
}

const BAND: BandSelection = BandSelection::ThirdOctave { frequency_hz: 1000.0 };

#[test]
fn boxes_sit_where_the_rigging_solver_puts_them() {
    let c = Catalog::new();
    let r = predict(&scene(vec![array("a", 3.0)]), BAND, 2.0, None, None, &c.ctx()).unwrap();
    let boxes = &r.arrays[0].boxes;
    assert_eq!(boxes.len(), 6);
    // Haut vers bas, la dernière à 7° vers le sol : le calage du stack.
    for w in boxes.windows(2) {
        assert!(w[0].origin.z > w[1].origin.z);
        assert!(w[1].axis.z <= w[0].axis.z + 1e-12);
    }
    let last = boxes[5].axis;
    assert!((last.z + 7f64.to_radians().sin()).abs() < 1e-9, "{last}");
    assert!(boxes.iter().all(|b| b.axis.x > 0.9 && (b.origin.y - 3.0).abs() < 1e-9));
    // Altitude saisie sur la grappe, puis imposée par la scène.
    assert!((r.arrays[0].bumper_height.unwrap() - 3.0).abs() < 1e-9);
    let mut raised = array("a", 3.0);
    raised.bumper_height = Some(5.0);
    let r2 = predict(&scene(vec![raised]), BAND, 2.0, None, None, &c.ctx()).unwrap();
    assert!((r2.arrays[0].boxes[0].origin.z - boxes[0].origin.z - 2.0).abs() < 1e-9);
}

#[test]
fn a_centred_array_is_symmetric_and_two_arrays_add_in_energy() {
    let c = Catalog::new();
    let one = predict(&scene(vec![array("a", 0.0)]), BAND, 2.0, None, None, &c.ctx()).unwrap();
    let s = &one.maps.surfaces[0];
    assert_eq!(s.points.len(), 3 * s.columns * s.rows);
    for row in s.levels_db.chunks(s.columns) {
        for (l, r) in row.iter().zip(row.iter().rev()) {
            assert!((l - r).abs() < 1e-6);
        }
    }
    let two = predict(&scene(vec![array("a", 0.0), array("b", 0.0)]), BAND, 2.0, None, None, &c.ctx()).unwrap();
    let gain = two.maps.reference_db.unwrap() - one.maps.reference_db.unwrap();
    assert!((gain - 3.01).abs() < 0.01, "{gain}");
}

#[test]
fn azimuth_turns_the_whole_array() {
    let c = Catalog::new();
    let mut a = array("a", 0.0);
    a.azimuth_deg = 90.0;
    let r = predict(&scene(vec![a]), BAND, 2.0, None, None, &c.ctx()).unwrap();
    assert!(r.arrays[0].boxes.iter().all(|b| b.axis.y > 0.9 && b.axis.x.abs() < 1e-9));
}

#[test]
fn a_missing_cluster_is_reported_without_losing_the_others() {
    let c = Catalog::new();
    let mut lost = array("b", 2.0);
    lost.cluster_id = "effacée".into();
    let r = predict(&scene(vec![array("a", 0.0), lost]), BAND, 2.0, None, None, &c.ctx()).unwrap();
    assert!(r.arrays[0].error.is_none() && r.arrays[1].error.is_some());
    assert!(r.maps.surfaces[0].stats.is_some());
}

#[test]
fn a_scene_without_active_array_has_surfaces_but_no_level() {
    let c = Catalog::new();
    let mut off = array("a", 0.0);
    off.enabled = false;
    let s = scene(vec![off]);
    let r = predict(&s, BandSelection::Wide, 2.0, None, None, &c.ctx()).unwrap();
    assert!(r.maps.surfaces[0].levels_db.is_empty() && r.maps.reference_db.is_none());
    assert_eq!(r.arrays[0].boxes.len(), 6, "la grappe reste dessinée");
    assert!(point_response(&resolve(&s, &c.ctx()).sound, DVec3::X, None, None).is_err());
}

/// Un groupe coupé fait taire ce qu'il contient, sans changer l'état propre des objets ;
/// masquer ou verrouiller ne change aucun niveau.
#[test]
fn a_group_mutes_its_content_and_hiding_changes_no_level() {
    let c = Catalog::new();
    let run = |s: &Scene| predict(s, BAND, 2.0, None, None, &c.ctx()).unwrap();
    let mut s = scene(vec![array("a", 0.0), array("b", 4.0)]);
    s.surfaces.push(Surface { id: "fond".into(), ..floor() });
    let both = run(&s);
    let layers = |enabled: bool, hidden: bool| {
        serde_json::from_value(serde_json::json!([
            { "id": "g", "hidden": hidden, "locked": hidden, "group": { "name": "Côté", "enabled": enabled, "layers": [
                { "id": "h", "group": { "name": "Dedans", "enabled": true, "layers": [{ "id": "b" }, { "id": "fond" }] } }
            ] } },
            { "id": "a" }, { "id": s.surfaces[0].id }
        ])).unwrap()
    };
    let hidden = run(&Scene { layers: layers(true, true), ..s.clone() });
    assert_eq!(hidden.maps.surfaces[0].levels_db, both.maps.surfaces[0].levels_db);
    let muted = run(&Scene { layers: layers(false, false), ..s.clone() });
    assert_eq!((muted.maps.surfaces.len(), muted.maps.excluded.len()), (1, 1));
    assert!(muted.maps.excluded[0].levels_db.is_empty() && !muted.maps.excluded[0].points.is_empty());
    assert_eq!(muted.arrays[1].boxes.len(), 6, "la grappe reste dessinée");
    s.arrays[1].enabled = false;
    s.surfaces[1].enabled = false;
    assert_eq!(muted.maps.surfaces[0].levels_db, run(&s).maps.surfaces[0].levels_db);
}

#[test]
fn the_point_response_agrees_with_the_map() {
    let c = Catalog::new();
    let s = scene(vec![array("a", 0.0)]);
    let map = predict(&s, BAND, 2.0, None, None, &c.ctx()).unwrap();
    let i = map.maps.surfaces[0].levels_db.len() / 2;
    let p = &map.maps.surfaces[0].points[3 * i..3 * i + 3];
    let r = point_response(&resolve(&s, &c.ctx()).sound, DVec3::new(p[0], p[1], p[2]), None, None).unwrap();
    let k = r.frequencies_hz.iter().position(|f| *f == 1000.0).unwrap();
    assert!((r.levels_db[k] - map.maps.surfaces[0].levels_db[i]).abs() < 1e-9);
}

#[test]
fn invalid_input_is_refused() {
    let c = Catalog::new();
    let mut s = scene(vec![array("a", 0.0)]);
    s.surfaces[0].length = 0.0;
    assert!(predict(&s, BAND, 2.0, None, None, &c.ctx()).is_err());
    let s = scene(vec![array("a", 0.0)]);
    assert!(predict(&s, BandSelection::ThirdOctave { frequency_hz: 5.0 }, 2.0, None, None, &c.ctx()).is_err());
}

/// Pas une assertion de vitesse, qui dépendrait de la machine : `--nocapture`
/// affiche le temps d'une carte réaliste.
#[test]
fn a_large_map_stays_bounded() {
    let c = Catalog::new();
    let s = scene(vec![array("a", 6.0), array("b", -6.0)]);
    for band in [BandSelection::Wide, BandSelection::ThirdOctave { frequency_hz: 12_500.0 }] {
        let t = std::time::Instant::now();
        let r = predict(&s, band, 0.01, None, None, &c.ctx()).unwrap();
        let n = r.maps.surfaces[0].levels_db.len();
        println!("{band:?} : {n} points en {:?}", t.elapsed());
        assert!(n < 7000);
    }
}

#[test]
fn the_slice_follows_its_array_and_never_moves_the_reference() {
    let c = Catalog::new();
    let mut a = array("a", 4.0);
    a.azimuth_deg = 30.0;
    let s = scene(vec![a]);
    let plain = predict(&s, BAND, 2.0, None, None, &c.ctx()).unwrap();
    let r = predict(&s, BAND, 2.0, Some("a"), None, &c.ctx()).unwrap();
    assert_eq!(r.maps.reference_db, plain.maps.reference_db);
    let slice = r.maps.slice.expect("coupe demandée");
    // Tous les points dans le plan vertical de l'axe de la grappe.
    let (sin, cos) = 30f64.to_radians().sin_cos();
    for p in slice.points.chunks(3) {
        assert!((-p[0] * sin + (p[1] - 4.0) * cos).abs() < 1e-9);
        assert!(p[2] >= -1e-9);
    }
    // Elle couvre la surface d'écoute la plus lointaine.
    let far = slice.points.chunks(3).map(|p| p[0] * cos + (p[1] - 4.0) * sin).fold(0.0, f64::max);
    assert!(far > 40.0, "{far}");
}

/// Des ballons sur le modèle d'une grappe changent sa carte, et l'app dit ce qu'elle suppose.
#[test]
fn balloons_reach_the_map_of_an_array() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/grain/exemples/enceinte");
    let out = std::env::temp_dir().join(format!("grappe-carte-ballons-{}.grain", std::process::id()));
    let mut grain = grain_format::pack(&source, &out).unwrap();
    let directivity = grappe_acoustics::Directivity::load(&mut grain, Some("isophase")).unwrap();
    std::fs::remove_file(&out).unwrap();

    let mut catalog = Catalog::new();
    let scene = scene(vec![array("a", 0.0)]);
    let band = BandSelection::ThirdOctave { frequency_hz: 1000.0 };
    let map = |catalog: &Catalog| predict(&scene, band, 2.0, None, None, &catalog.ctx()).unwrap().maps;
    let before = map(&catalog);
    catalog.balloons.speakers.get_mut("sa303-isophase").unwrap().imported = Some(std::sync::Arc::new(directivity));
    let after = map(&catalog);
    let levels = |m: &grappe_acoustics::LevelMaps| m.surfaces[0].levels_db.clone();
    assert!(levels(&after).iter().all(|l| l.is_finite()));
    assert!(levels(&before).iter().zip(levels(&after)).any(|(a, b)| (a - b).abs() > 1.0));
    let said = after.assumptions.join("\n");
    for expected in ["ballons complexes", "Données d'exemple", "entrées hf, lf", "sans effet des voisines"] {
        assert!(said.contains(expected), "« {expected} » manque dans :\n{said}");
    }
    assert!(!said.contains("horizontale supposée"), "le ballon importé la donne");
}

/// Un pavé de 10 m de large, 4 de haut et 1 d'épaisseur, écrit comme le fait `src/lib/glb.ts`.
fn wall_file() -> Vec<u8> {
    let corner = |i: usize| [[-5f32, 5.0][i & 1], [0.0, 4.0][i >> 1 & 1], [-0.5, 0.5][i >> 2]];
    let quads = [[0u32, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
    let index: Vec<u32> = quads.iter().flat_map(|[a, b, c, d]| [*a, *b, *c, *a, *c, *d]).collect();
    let mut body: Vec<u8> = (0..8).flat_map(corner).flat_map(f32::to_le_bytes).collect();
    let split = body.len();
    body.extend(index.iter().flat_map(|i| i.to_le_bytes()));
    // Deux couleurs : deux parties du même maillage.
    let json = serde_json::json!({
        "asset": { "version": "2.0" },
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1 }, { "attributes": { "POSITION": 0 }, "indices": 2 }] }],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3" },
            { "bufferView": 1, "byteOffset": 0, "componentType": 5125, "count": 12, "type": "SCALAR" },
            { "bufferView": 1, "byteOffset": 48, "componentType": 5125, "count": 24, "type": "SCALAR" }
        ],
        "bufferViews": [{ "byteOffset": 0 }, { "byteOffset": split }]
    });
    let mut json = serde_json::to_vec(&json).unwrap();
    json.resize(json.len().next_multiple_of(4), b' ');
    let word = |v: usize| (v as u32).to_le_bytes();
    let head = [*b"glTF", word(2), word(28 + json.len() + body.len()), word(json.len()), *b"JSON"].concat();
    [head, json, word(body.len()).to_vec(), b"BIN\0".to_vec(), body].concat()
}

/// Un mur en béton et un sol, posés dans un projet, renvoient le son ; coupés ou sans matériau, non.
#[test]
fn the_ground_and_the_objects_of_a_project_send_sound_back() {
    let mut c = Catalog::new();
    c.shapes.shapes.insert("mur".into(), Shape::read(&wall_file(), 1000.0).unwrap().into());
    let mut s = scene(vec![array("a", 0.0)]);
    let level = |s: &Scene, c: &Catalog| {
        let maps = predict(s, BAND, 2.0, None, None, &c.ctx()).unwrap().maps;
        (maps.reference_db.unwrap(), maps.assumptions.join("\n"))
    };
    let (dry, said) = level(&s, &c);
    assert!(said.contains("Champ direct seul"));

    s.ground_material_id = Some("beton".into());
    let (ground, said) = level(&s, &c);
    assert!(ground > dry + 0.5 && said.contains("le sol (Béton)"), "{dry} puis {ground}");

    s.scenery = serde_json::from_value(serde_json::json!([{
        "id": "mur", "name": "Mur", "file": "", "unitMm": 1000.0, "tiltDeg": [90.0, 0.0],
        "x": 46.0, "y": 0.0, "z": 0.0, "azimuthDeg": 0.0, "opacity": 1.0
    }]))
    .unwrap();
    // Sans matériau : un simple décor.
    assert_eq!(level(&s, &c).0, ground);
    s.scenery[0].material_id = Some("beton".into());
    let (wall, said) = level(&s, &c);
    assert!(wall > ground && said.contains("6 faces"), "{ground} puis {wall}");
    s.scenery[0].enabled = false;
    assert_eq!(level(&s, &c).0, ground);

    c.materials.clear();
    let (lost, said) = level(&s, &c);
    assert!(lost == dry && said.contains("son matériau a été supprimé"));
}
