//! Les enceintes posées : subs et points sources, avec ou sans grappe.

mod common;

use grappe_core::scene::Scene;
use grappe_acoustics::hearing::arrivals;
use grappe_acoustics::scene::Phase;
use grappe_acoustics::source::{Complex, Radiator};
use grappe_acoustics::{autofilter, point_response, BandSelection};
use grappe_core::prediction::{predict, resolve, PredictionContext, PredictionResult};
use grappe_rigging::bumper::BumperModel;
use grappe_core::cabinet::CabinetModel;
use grappe_rigging::cluster::Cluster;
use grappe_rigging::settings::Settings;
use grappe_core::speaker::{rigging, SpeakerModel};
use serde_json::{json, Value};

macro_rules! asset {
    ($path:literal) => {
        serde_json::from_str(include_str!(concat!("../../../", $path))).unwrap()
    };
}

fn models() -> Vec<CabinetModel> {
    let model = |id: &str, kind: &str, band: [f64; 2]| {
        json!({
            "id": id, "name": id, "kind": kind, "width": 600.0, "height": 500.0, "depth": 700.0,
            "massKg": 40.0, "bandHz": band, "coverageHorizontalDeg": 90.0, "coverageVerticalDeg": 60.0
        })
    };
    [model("fill", "pointSource", [80.0, 18_000.0]), model("sub", "subwoofer", [30.0, 90.0])]
        .map(|v| serde_json::from_value(v).unwrap())
        .to_vec()
}

/// Un sub qui se vole : la caisse et le perçage de la CCA, sans guide.
fn flown_sub() -> SpeakerModel {
    let mut raw: Value = asset!("pieces/sa303/speakers/sa303-cca.json");
    raw["id"] = json!("flown-sub");
    raw["acoustics"]["direct"] = json!({ "kind": "subwoofer", "bandHz": [30.0, 90.0] });
    let mut below = raw["compatibleBelow"][0].clone();
    below["speakerModelId"] = json!("flown-sub");
    raw["compatibleBelow"].as_array_mut().unwrap().push(below);
    serde_json::from_value(raw).unwrap()
}

/// Une grappe de deux subs au-dessus de deux CCA, montage livré par ailleurs.
fn mixed_cluster() -> Cluster {
    let mut raw: Value = serde_json::from_str(include_str!("data/b2c5e973-1557-4fc6-b025-02708d5150e2.json")).unwrap();
    raw["speakerModelIds"] = json!(["flown-sub", "flown-sub", "sa303-cca", "sa303-cca"]);
    raw["joints"] = json!([{ "splay": 0.0 }, { "splay": 0.0 }, { "splay": 20.0 }]);
    raw["imposedTilt"] = Value::Null;
    serde_json::from_value(raw).unwrap()
}

fn bumper() -> BumperModel {
    let mut raw: Value = asset!("pieces/sa303/bumpers/sa303-bumper.json");
    let accepts = json!({ "speakerModelId": "flown-sub", "flown": true, "stacked": true });
    raw["compatibleSpeakers"].as_array_mut().unwrap().push(accepts);
    serde_json::from_value(raw).unwrap()
}

fn array(id: &str, cluster: &Cluster) -> Value {
    json!({
        "id": id, "name": id, "clusterId": cluster.id, "x": 0.0, "y": 0.0, "bumperHeight": null,
        "azimuthDeg": 0.0, "gainDb": 0.0, "enabled": true
    })
}

fn cabinet(id: &str, model: &str, x: f64, y: f64) -> Value {
    json!({
        "id": id, "name": id, "modelId": model, "x": x, "y": y, "z": 0.0, "azimuthDeg": 0.0,
        "tiltDeg": 0.0, "gainDb": 0.0, "delayMs": 0.0, "inverted": false, "enabled": true
    })
}

fn scene(arrays: Value, cabinets: Value) -> Scene {
    serde_json::from_value(json!({
        "id": "s", "name": "s",
        "atmosphere": { "temperatureC": 20.0, "humidityPct": 50.0, "pressureKpa": 101.325 },
        "arrays": arrays, "cabinets": cabinets,
        "surfaces": [{
            "id": "sol", "name": "sol", "role": "audience", "x": 5.0, "y": 0.0, "z": 0.0,
            "azimuthDeg": 0.0, "inclineDeg": 0.0, "length": 20.0, "frontWidth": 10.0,
            "rearWidth": 10.0, "earHeight": 1.7, "enabled": true, "maxRelativeDb": null,
            "targetLevelsDba": null
        }]
    }))
    .unwrap()
}

fn with<T>(clusters: &[Cluster], run: impl FnOnce(&PredictionContext) -> T) -> T {
    let (speakers, cabinets) = ([asset!("pieces/sa303/speakers/sa303-isophase.json"), asset!("pieces/sa303/speakers/sa303-cca.json"), flown_sub()], models());
    run(&PredictionContext {
        clusters,
        speakers: &speakers,
        bumpers: &[bumper()],
        bumper_bars: &[asset!("pieces/sa303/bumper-bars/sa303-bumper-bar.json")],
        settings: &Settings::default(),
        targets: &[asset!("src-tauri/assets/targets/techno.json")],
        cabinets: &cabinets,
        balloons: &common::balloons(&speakers, &cabinets),
        materials: &[],
        shapes: &Default::default(),
        waves: None,
    })
}

fn run(s: &Scene, f: f64) -> PredictionResult {
    let band = BandSelection::ThirdOctave { frequency_hz: f };
    with(&[], |ctx| predict(s, band, 1.0, None, None, ctx)).unwrap()
}

/// Niveau (dB) d'une scène en un point, au tiers d'octave demandé.
fn level(s: &Scene, point: [f64; 3], f: f64) -> f64 {
    let r = with(&[], |ctx| point_response(&resolve(s, ctx).sound, point.into(), None, None)).unwrap();
    r.levels_db[r.frequencies_hz.iter().position(|x| *x == f).unwrap()]
}

#[test]
fn a_scene_saved_before_cabinets_still_loads() {
    let mut raw = serde_json::to_value(scene(json!([]), json!([]))).unwrap();
    raw.as_object_mut().unwrap().remove("cabinets");
    assert!(serde_json::from_value::<Scene>(raw).unwrap().cabinets.is_empty());
}

#[test]
fn a_cabinet_stands_on_its_base_and_tilts_nose_down() {
    let mut c = cabinet("a", "fill", 2.0, 1.0);
    let flat = run(&scene(json!([]), json!([c])), 1000.0).cabinets[0].boxes[0].clone();
    let lowest = flat.corners.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
    assert!(lowest.abs() < 1e-9);
    assert!((flat.origin.x - 2.35).abs() < 1e-9 && (flat.origin.z - 0.25).abs() < 1e-9);
    c["tiltDeg"] = json!(20.0);
    let tilted = run(&scene(json!([]), json!([c])), 1000.0).cabinets[0].boxes[0].clone();
    assert!((tilted.axis.z + 20f64.to_radians().sin()).abs() < 1e-9);
}

#[test]
fn a_point_source_is_six_db_down_at_its_nominal_coverage() {
    let s = scene(json!([]), json!([cabinet("a", "fill", 0.0, 0.0)]));
    let at = |azimuth: f64| {
        let (y, x) = azimuth.to_radians().sin_cos();
        level(&s, [0.35 + 10.0 * x, 10.0 * y, 0.25], 2000.0)
    };
    assert!((at(0.0) - at(45.0) - 6.0).abs() < 0.05, "{}", at(0.0) - at(45.0));
    assert!((at(45.0) - at(-45.0)).abs() < 1e-6);
}

#[test]
fn a_sub_plays_low_and_nothing_else_everywhere_alike() {
    let s = scene(json!([]), json!([cabinet("a", "sub", 0.0, 0.0)]));
    let (front, back) = ([10.35, 0.0, 0.25], [-9.65, 0.0, 0.25]);
    assert!((level(&s, front, 50.0) - level(&s, back, 50.0)).abs() < 1e-6);
    assert!(level(&s, front, 50.0) - level(&s, front, 1000.0) > 40.0);
}

#[test]
fn subs_interfere_and_delay_or_polarity_change_it() {
    let point = [10.0, 0.0, 0.25];
    let one = scene(json!([]), json!([cabinet("a", "sub", 0.0, 2.0)]));
    let pair = |edit: fn(&mut Value)| {
        let mut b = cabinet("b", "sub", 0.0, -2.0);
        edit(&mut b);
        level(&scene(json!([]), json!([cabinet("a", "sub", 0.0, 2.0), b])), point, 50.0)
    };
    let alone = level(&one, point, 50.0);
    assert!((pair(|_| {}) - alone - 6.0).abs() < 0.05);
    // Une demi-période à 50 Hz, ou l'inversion : les deux s'annulent dans l'axe.
    assert!(pair(|b| b["inverted"] = json!(true)) < alone - 40.0);
    assert!(pair(|b| b["delayMs"] = json!(10.0)) < alone - 10.0);
}

#[test]
fn a_missing_or_absurd_model_only_silences_its_own_cabinet() {
    let r = run(&scene(json!([]), json!([cabinet("a", "perdu", 0.0, 0.0), cabinet("b", "fill", 0.0, 0.0)])), 1000.0);
    assert!(r.cabinets[0].error.as_ref().unwrap().contains("introuvable"));
    assert!(r.cabinets[1].error.is_none());
    assert!(r.maps.reference_db.is_some());
    let mut bad = models().remove(0);
    bad.band_hz = [500.0, 100.0];
    assert!(bad.check().is_err());
}

#[test]
fn an_array_reports_the_same_loads_as_the_rigging_solver() {
    let cluster: Cluster = serde_json::from_str(include_str!("data/b2c5e973-1557-4fc6-b025-02708d5150e2.json")).unwrap();
    let array = json!({
        "id": "a", "name": "a", "clusterId": cluster.id, "x": 0.0, "y": 0.0, "bumperHeight": null,
        "azimuthDeg": 0.0, "gainDb": 0.0, "enabled": true
    });
    let band = BandSelection::ThirdOctave { frequency_hz: 1000.0 };
    let clusters = [cluster];
    let (loads, solved) = with(&clusters, |ctx| {
        let r = predict(&scene(json!([array]), json!([])), band, 2.0, None, None, ctx).unwrap();
        let solved = grappe_rigging::compute_cluster(
            &rigging(ctx.speakers), &clusters[0], ctx.settings, &ctx.bumpers[0], ctx.bumper_bars,
        )
        .unwrap();
        (r.arrays[0].loads.clone().unwrap(), solved)
    });
    let rigging = solved.bumper_view.rigging.as_ref().unwrap();
    assert_eq!(loads.hoists.len(), rigging.points.len() + usize::from(solved.pull_back_tension_n > 0.0));
    assert_eq!(loads.hoists[0].tension_n, rigging.points[0].tension_n);
    assert!(loads.mass_kg > solved.total_mass_kg);
    assert!(loads.utilization_worst > 0.0);
}

#[test]
fn placed_subs_anchor_the_target() {
    let mut s = scene(json!([]), json!([cabinet("a", "sub", 0.0, 0.0), cabinet("b", "fill", 0.0, 0.0)]));
    s.target = Some(serde_json::from_value(json!({
        "groupId": "techno", "levelDba": 100.0, "referenceM": 20.0, "dropPerDoublingDb": 6.0
    })).unwrap());
    let edges = |s: &Scene| run(s, 1000.0).maps.surfaces[0].target.as_ref().unwrap().edges_dba;
    let near = edges(&s);
    s.cabinets[0].x = -30.0;
    let far = edges(&s);
    assert!(near[0] - near[1] > far[0] - far[1] + 1.0, "{near:?} {far:?}");
}

#[test]
fn without_subs_the_target_starts_from_the_playing_sources() {
    let target = json!({ "groupId": "techno", "levelDba": 100.0, "referenceM": 20.0, "dropPerDoublingDb": 6.0 });
    let edges = |kind: &str| {
        let mut s = scene(json!([]), json!([cabinet("a", kind, 0.0, 0.0)]));
        s.target = Some(serde_json::from_value(target.clone()).unwrap());
        run(&s, 1000.0).maps.surfaces[0].target.as_ref().unwrap().edges_dba
    };
    assert_eq!(edges("fill"), edges("sub"));
}

#[test]
fn a_line_source_box_can_stand_alone() {
    let r = run(&scene(json!([]), json!([cabinet("a", "sa303-cca", 2.0, 0.0)])), 1000.0);
    let body = &r.cabinets[0].boxes[0];
    let lowest = body.corners.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
    assert!(lowest.abs() < 1e-9 && (body.origin.z - 0.275).abs() < 1e-9);
    // La face avant est plus haute que l'arrière.
    assert!(body.corners[0].z > body.corners[1].z);
    assert!(r.maps.reference_db.is_some());
}

#[test]
fn a_cluster_can_mix_subs_and_line_source() {
    let clusters = [mixed_cluster()];
    let mut s = scene(json!([array("a", &clusters[0])]), json!([]));
    s.target = Some(serde_json::from_value(json!({
        "groupId": "techno", "levelDba": 100.0, "referenceM": 20.0, "dropPerDoublingDb": 6.0
    })).unwrap());
    let (view, response, filters, files) = with(&clusters, |ctx| {
        let band = BandSelection::ThirdOctave { frequency_hz: 1000.0 };
        let view = predict(&s, band, 2.0, None, None, ctx).unwrap();
        let response = point_response(&resolve(&s, ctx).sound, [15.0, 0.0, 1.7].into(), None, None).unwrap();
        let filters = autofilter::compute(&resolve(&s, ctx).sound).unwrap().filters;
        let files = autofilter::export(&resolve(&s, ctx).sound, &filters).unwrap();
        (view, response, filters, files)
    });
    // Le rigging traite le sub comme une boîte, et ses subs ancrent la cible.
    assert_eq!(view.arrays[0].boxes.len(), 4);
    assert!(view.arrays[0].loads.is_some() && view.maps.surfaces[0].target.is_some());
    // La réponse descend jusqu'aux bandes des subs.
    assert!(response.frequencies_hz[0] < 40.0);
    // L'autofilter ne règle que les deux CCA, et garde leurs vrais numéros.
    let gains = &filters.arrays[0].gains_db;
    assert_eq!(gains.len(), 4);
    assert!(gains[..2].iter().flatten().all(|g| *g == 0.0));
    let names: Vec<_> = files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names, ["01_a_boite-03.txt", "01_a_boite-04.txt", "LISEZMOI.txt"]);
}

#[test]
fn flown_and_placed_subs_interfere() {
    let clusters = [mixed_cluster()];
    let at = |inverted: bool| {
        let mut sub = cabinet("s", "sub", 0.0, 0.0);
        sub["inverted"] = json!(inverted);
        let s = scene(json!([array("a", &clusters[0])]), json!([sub]));
        let r = with(&clusters, |ctx| point_response(&resolve(&s, ctx).sound, [60.0, 0.0, 1.7].into(), None, None)).unwrap();
        r.levels_db[r.frequencies_hz.iter().position(|f| *f == 40.0).unwrap()]
    };
    // Les CCA de la grappe jouent aussi à 40 Hz et remplissent le creux.
    assert!(at(false) > at(true) + 2.0, "{} {}", at(false), at(true));
}

/// Une grappe d'une boîte et un sub, réglés à la main.
fn top_and_sub(edit: impl Fn(&mut Value)) -> (Vec<Cluster>, Scene) {
    let mut cluster = mixed_cluster();
    cluster.speaker_model_ids = vec!["sa303-cca".into()];
    cluster.joints.clear();
    let mut top = array("tete", &cluster);
    edit(&mut top);
    let s = scene(json!([top]), json!([cabinet("sub", "sub", 0.0, 0.0)]));
    (vec![cluster], s)
}

fn response(clusters: &[Cluster], s: &Scene, point: [f64; 3], f: f64) -> f64 {
    let r = with(clusters, |ctx| point_response(&resolve(s, ctx).sound, point.into(), None, None)).unwrap();
    r.levels_db[r.frequencies_hz.iter().position(|x| *x == f).unwrap()]
}

#[test]
fn an_array_sums_with_the_subs_in_phase_down_low_only() {
    let point = [15.0, 1.0, 1.7];
    let at = |f: f64, edit: &dyn Fn(&mut Value)| {
        let (clusters, s) = top_and_sub(edit);
        response(&clusters, &s, point, f)
    };
    // La même somme, refaite à la main à partir de chaque enceinte seule.
    for (delay_ms, inverted) in [(0.0, false), (0.0, true), (4.0, false), (7.5, true)] {
        let edit = |a: &mut Value| {
            a["delayMs"] = json!(delay_ms);
            a["inverted"] = json!(inverted);
        };
        let (clusters, s) = top_and_sub(edit);
        let expected = with(&clusters, |ctx| {
            let sound = resolve(&s, ctx).sound;
            let mean = (0..5).map(|i| {
                let f = 80.0 * 2f64.powf(((f64::from(i) + 0.5) / 5.0 - 0.5) / 3.0);
                let mut sum = Complex::default();
                for p in sound.sources() {
                    sum.add(Radiator::new(*p, f, sound.atmosphere.speed_of_sound(), sound.atmosphere.absorption_db_per_m(f)).pressure(point.into()));
                }
                sum.norm_sqr() / 5.0
            });
            10.0 * mean.sum::<f64>().log10()
        });
        assert!((at(80.0, &edit) - expected).abs() < 1e-9, "{delay_ms} ms");
    }
    let flipped = |a: &mut Value| a["inverted"] = json!(true);
    let late = |a: &mut Value| a["delayMs"] = json!(6.0);
    let plain = |_: &mut Value| {};
    assert!((at(80.0, &plain) - at(80.0, &flipped)).abs() > 1.0);
    assert!((at(80.0, &plain) - at(80.0, &late)).abs() > 0.5);
    // Plus haut, la grappe garde son niveau quels que soient son retard et sa polarité.
    for f in [400.0, 1000.0, 8000.0] {
        assert!((at(f, &plain) - at(f, &flipped)).abs() < 1e-9, "{f} Hz");
        assert!((at(f, &plain) - at(f, &late)).abs() < 1e-9, "{f} Hz");
    }
}

#[test]
fn an_array_delay_is_heard() {
    let first = |delay_ms: f64| {
        let (clusters, s) = top_and_sub(|a| a["delayMs"] = json!(delay_ms));
        with(&clusters, |ctx| {
            let sound = resolve(&s, ctx).sound;
            let all = arrivals(&sound, [15.0, 0.0, 1.7].into(), None).unwrap();
            let of = |id: &str| all.iter().find(|a| a.id == id).unwrap().delay_s;
            of("tete") - of("sub")
        })
    };
    assert!((first(30.0) - first(0.0) - 0.030).abs() < 1e-9);
}

fn setup(module: &str, shape: &str, count: usize) -> Value {
    json!({
        "module": module, "depthCount": 3, "depthSpacingM": 1.4, "balanced": true,
        "shape": shape, "count": count, "spacingM": 1.0, "angleDeg": 60.0
    })
}

/// Un montage est un raccourci : les mêmes caisses, posées et réglées une à une,
/// donnent la même carte.
#[test]
fn a_sub_setup_equals_its_boxes_placed_by_hand() {
    for (module, shape) in [("endfire", "arc"), ("gradient", "virtualArc"), ("flipped", "line")] {
        let mut whole = cabinet("m", "sub", 1.0, -2.0);
        whole["setup"] = setup(module, shape, 4);
        whole["azimuthDeg"] = json!(20.0);
        whole["gainDb"] = json!(-3.0);
        whole["delayMs"] = json!(2.0);
        whole["inverted"] = json!(true);
        let r = run(&scene(json!([]), json!([whole.clone()])), 63.0);
        let view = &r.cabinets[0];
        assert_eq!((view.error.as_ref(), view.boxes.len()), (None, view.drives.len()));
        let hand: Vec<Value> = view.boxes.iter().zip(&view.drives).enumerate().map(|(i, (b, d))| {
            let mut one = cabinet(&i.to_string(), "sub", b.center.x, b.center.y);
            one["z"] = json!(b.center.z - 0.25);
            one["azimuthDeg"] = json!(b.axis.y.atan2(b.axis.x).to_degrees());
            one["gainDb"] = json!(d.gain_db);
            one["delayMs"] = json!(d.delay_ms);
            one["inverted"] = json!(d.inverted);
            one
        }).collect();
        let by_hand = run(&scene(json!([]), json!(hand)), 63.0);
        for (a, b) in r.maps.surfaces[0].levels_db.iter().zip(&by_hand.maps.surfaces[0].levels_db) {
            assert!((a - b).abs() < 1e-6, "{module} {shape} : {a} et {b}");
        }
    }
}

#[test]
fn a_setup_points_where_it_is_turned_and_stands_on_its_base() {
    let mut c = cabinet("m", "sub", 0.0, 0.0);
    c["setup"] = setup("gradient", "line", 1);
    c["azimuthDeg"] = json!(90.0);
    let s = scene(json!([]), json!([c]));
    let (front, back) = (level(&s, [0.0, 40.0, 0.25], 63.0), level(&s, [0.0, -40.0, 0.25], 63.0));
    assert!(front - back > 20.0, "{:.1} dB", front - back);
    let mut c = cabinet("m", "sub", 0.0, 0.0);
    c["setup"] = setup("flipped", "line", 1);
    c["z"] = json!(0.5);
    let view = &run(&scene(json!([]), json!([c])), 63.0).cabinets[0];
    let base = |i: usize| view.boxes[i].corners.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
    assert!((0..3).all(|i| (base(i) - 0.5 - 0.5 * i as f64).abs() < 1e-9));
    assert!(view.drives[1].reversed && view.boxes[1].axis.x < -0.99);
    assert!((view.drives[1].delay_ms - 0.7 / 343.0 * 1000.0).abs() < 0.02);
}

#[test]
fn only_subs_make_a_setup_and_older_projects_have_none() {
    let mut c = cabinet("m", "fill", 0.0, 0.0);
    c["setup"] = setup("endfire", "line", 2);
    let r = run(&scene(json!([]), json!([c, cabinet("s", "sub", 0.0, 1.0)])), 63.0);
    assert!(r.cabinets[0].error.is_some() && r.cabinets[0].boxes.is_empty());
    assert!(r.cabinets[1].error.is_none());
    let s = scene(json!([]), json!([cabinet("s", "sub", 0.0, 1.0)]));
    assert!(s.cabinets[0].setup.is_none());
}

/// Deux points sources sur un public long : une devant, une en rappel, trop forte.
fn two_fills() -> Scene {
    let mut late = cabinet("rappel", "fill", 14.0, 0.0);
    late["z"] = json!(3.0);
    late["gainDb"] = json!(4.0);
    let mut s = scene(json!([]), json!([cabinet("face", "fill", 0.0, 0.0), late, cabinet("sub", "sub", 0.0, 2.0)]));
    s.surfaces[0].length = 30.0;
    s
}

#[test]
fn the_autofilter_tunes_cabinets_without_any_array() {
    let s = two_fills();
    let r = with(&[], |ctx| autofilter::compute(&resolve(&s, ctx).sound)).unwrap();
    println!("σ {:.2} → {:.2} dB", r.std_before_db, r.std_after_db);
    // Les subs n'ont pas de filtre.
    let ids: Vec<_> = r.filters.arrays.iter().map(|a| a.array_id.as_str()).collect();
    assert_eq!(ids, ["face", "rappel"]);
    assert!(r.std_after_db < r.std_before_db - 0.2);
    assert!(r.filters.arrays.iter().flat_map(|a| a.gains_db.iter().flatten()).all(|g| (-6.0..=0.0).contains(g)));

    // La carte applique ces filtres et retrouve le bilan.
    let std = |f: f64, filters: Option<&autofilter::FilterSet>| {
        let band = BandSelection::ThirdOctave { frequency_hz: f };
        let map = with(&[], |ctx| predict(&s, band, 0.5, None, filters, ctx)).unwrap();
        map.maps.surfaces[0].stats.as_ref().unwrap().std_db
    };
    let bands = [1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0, 8000.0, 10_000.0, 12_500.0];
    for (filters, said) in [(None, r.std_before_db), (Some(&r.filters), r.std_after_db)] {
        let shown = bands.iter().map(|&f| std(f, filters)).sum::<f64>() / bands.len() as f64;
        assert!((shown - said).abs() < 0.15, "carte {shown:.2}, bilan {said:.2}");
    }

    let files = with(&[], |ctx| autofilter::export(&resolve(&s, ctx).sound, &r.filters)).unwrap();
    assert_eq!(files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["01_face.txt", "02_rappel.txt", "LISEZMOI.txt"]);
    assert!(files[2].1.contains("Point source") && !files[2].1.contains("Line source, CCA"), "{}", files[2].1);
}

#[test]
fn a_single_cabinet_gets_the_target_timbre_and_a_sub_nothing() {
    let mut s = scene(json!([]), json!([cabinet("a", "sa303-cca", 0.0, 0.0), cabinet("b", "fill", 0.0, 0.0)]));
    for keep in ["a", "b"] {
        s.cabinets.iter_mut().for_each(|c| c.enabled = c.id == keep);
        // Seule et sans cible, il n'y a rien à égaliser.
        s.target = None;
        let r = with(&[], |ctx| autofilter::compute(&resolve(&s, ctx).sound)).unwrap();
        assert!(r.filters.arrays[0].gains_db.iter().flatten().all(|g| g.abs() < 0.01));

        // Avec une cible, la carte suit son timbre au-dessus comme au-dessous du raccord.
        s.target = Some(serde_json::from_value(json!({
            "groupId": "techno", "levelDba": 100.0, "referenceM": 20.0, "dropPerDoublingDb": 6.0
        })).unwrap());
        let (r, notice, gaps) = with(&[], |ctx| {
            let sound = resolve(&s, ctx).sound;
            let r = autofilter::compute(&sound).unwrap();
            let notice = autofilter::export(&sound, &r.filters).unwrap().pop().unwrap().1;
            let gap = |filters| {
                let p = point_response(&sound, [15.0, 0.0, 1.7].into(), Some("sol"), filters).unwrap();
                let target = p.target_db.unwrap();
                let gaps: Vec<f64> = p.frequencies_hz.iter().zip(p.levels_db.iter().zip(target))
                    .filter(|(f, _)| (200.0..=10_000.0).contains(*f)).map(|(_, (l, t))| l - t).collect();
                let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
                (gaps.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / gaps.len() as f64).sqrt()
            };
            let gaps = [gap(None), gap(Some(&r.filters))];
            (r, notice, gaps)
        });
        assert!(gaps[1] < 0.6 * gaps[0], "{keep} : {gaps:?}");
        // La notice dit sur quelle voie charger le FIR.
        assert_eq!(notice.contains("voie medium/aigu"), keep == "a");
        assert_eq!(notice.contains("Point source (toute l'enceinte)"), keep == "b");
        // Sur une point source, les IIR passent dans toute l'enceinte : ils s'éteignent avant l'aigu.
        let above: f64 = r.timbre.unwrap().low.iter().map(|l| l.filter.response_db(800.0)).sum();
        assert!(above.abs() < 0.3, "{above}");
    }
    let s = scene(json!([]), json!([cabinet("sub", "sub", 0.0, 0.0)]));
    let e = with(&[], |ctx| autofilter::compute(&resolve(&s, ctx).sound)).unwrap_err();
    assert!(e.contains("aucune enceinte à régler"), "{e}");
}

/// Alignées, les sources s'ajoutent sans s'annuler, quels que soient retard et polarité ; ce
/// que chacune fait seule ne bouge pas.
#[test]
fn perfect_alignment_forgets_delays_and_polarities_between_sources() {
    let at = |f: f64, ideal: bool, keep: [bool; 2], edit: &dyn Fn(&mut Value)| {
        let (clusters, mut s) = top_and_sub(edit);
        s.phase = if ideal { Phase::Ideal } else { Phase::Real };
        (s.arrays[0].enabled, s.cabinets[0].enabled) = (keep[0], keep[1]);
        let band = BandSelection::ThirdOctave { frequency_hz: f };
        with(&clusters, |ctx| predict(&s, band, 2.0, None, None, ctx)).unwrap().maps.surfaces[0].levels_db[0]
    };
    let plain = |_: &mut Value| {};
    let wrong = |a: &mut Value| (a["delayMs"], a["inverted"]) = (json!(6.0), json!(true));
    for f in [100.0, 125.0, 160.0] {
        let all = at(f, true, [true, true], &plain);
        assert!((all - at(f, true, [true, true], &wrong)).abs() < 1e-9, "{f} Hz");
        assert!(all >= at(f, false, [true, true], &plain) - 1e-9, "{f} Hz");
        assert!(all > at(f, false, [true, false], &plain).max(at(f, false, [false, true], &plain)), "{f} Hz");
    }
    for keep in [[true, false], [false, true]] {
        assert!((at(100.0, true, keep, &wrong) - at(100.0, false, keep, &plain)).abs() < 1e-9);
    }
}

/// Un montage cardioïde annule exprès : aligné ou non, son arrière reste creux.
#[test]
fn perfect_alignment_keeps_what_a_sub_setup_does() {
    let mut sub = cabinet("sub", "sub", 0.0, 0.0);
    sub["setup"] = setup("gradient", "line", 1);
    let mut s = scene(json!([]), json!([sub]));
    let real = [[20.0, 0.0, 1.0], [-20.0, 0.0, 1.0]].map(|p| level(&s, p, 63.0));
    s.phase = Phase::Ideal;
    let ideal = [[20.0, 0.0, 1.0], [-20.0, 0.0, 1.0]].map(|p| level(&s, p, 63.0));
    assert!(real[0] - real[1] > 6.0, "{real:?}");
    assert!(real.iter().zip(ideal).all(|(a, b)| (a - b).abs() < 1e-9), "{real:?} {ideal:?}");
}

/// Deux tops de part et d'autre et un sub mono. Par côté, le sub s'ajoute toujours en phase ;
/// la gauche et la droite gardent leur interférence.
#[test]
fn the_ideal_phase_by_side_leaves_left_and_right_alone() {
    let top = |id: &str, y: f64, channel: &str, delay_ms: f64| {
        let mut c = cabinet(id, "sa303-cca", 0.0, y);
        c["matrix"] = json!([{ "channel": channel, "gainDb": 0.0 }]);
        c["delayMs"] = json!(delay_ms);
        c
    };
    let at = |phase: Phase, delay_ms: f64, sub: bool| {
        let mut s = scene(json!([]), json!([top("l", -4.0, "L", delay_ms), top("r", 4.0, "R", 0.0), cabinet("sub", "sub", 0.0, 0.0)]));
        s.phase = phase;
        s.cabinets[2].enabled = sub;
        run(&s, 100.0).maps.surfaces[0].levels_db.clone()
    };
    let gap = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    let tops = at(Phase::Real, 0.0, false);
    assert!(gap(&at(Phase::Sides, 0.0, false), &tops) < 0.5, "sans retard, L/R seuls : la vraie carte");
    assert!(gap(&at(Phase::Ideal, 0.0, false), &tops) > 6.0, "partout, leurs creux disparaissent");
    let sides = at(Phase::Sides, 0.0, true);
    assert!(gap(&sides, &at(Phase::Sides, 7.0, true)) < 1e-9, "les retards sont ignorés");
    assert!(sides.iter().zip(&tops).all(|(all, tops)| all > tops), "le sub n'annule jamais");
}

#[test]
fn a_project_saved_as_aligned_opens_with_its_stereo_image() {
    let read = |key: &str, value: Value| {
        let mut v = serde_json::to_value(scene(json!([]), json!([]))).unwrap();
        v.as_object_mut().unwrap().remove("phase");
        v[key] = value;
        serde_json::from_value::<Scene>(v).unwrap().phase
    };
    assert_eq!(read("name", json!("sans")), Phase::Real);
    assert_eq!([false, true].map(|b| read("aligned", json!(b))), [Phase::Real, Phase::Sides]);
    for phase in [Phase::Real, Phase::Sides, Phase::Ideal] {
        assert_eq!(read("phase", serde_json::to_value(phase).unwrap()), phase);
    }
}
