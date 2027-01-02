//! Le gain proposé : chaque source rejoint la cible dans sa zone.

mod common;

use grappe_acoustics::gains::propose;
use grappe_core::scene::Scene;
use grappe_acoustics::{point_response, GainProposal, GainStatus};
use grappe_core::prediction::{resolve, PredictionContext};
use grappe_core::cabinet::CabinetModel;
use grappe_rigging::cluster::Cluster;
use grappe_rigging::settings::Settings;
use serde_json::{json, Value};

macro_rules! asset {
    ($path:literal) => {
        serde_json::from_str(include_str!(concat!("../../../", $path))).unwrap()
    };
}

const MAIN: &str = "989b39d5-f116-4b36-8bf1-52af93440ee8";
const DELAY: &str = "d0fed216-7f37-47c1-b8d6-29711572af7b";

fn with<T>(run: impl FnOnce(&PredictionContext) -> T) -> T {
    let clusters: [Cluster; 2] = [
        serde_json::from_str(include_str!("data/989b39d5-f116-4b36-8bf1-52af93440ee8.json")).unwrap(),
        serde_json::from_str(include_str!("data/d0fed216-7f37-47c1-b8d6-29711572af7b.json")).unwrap(),
    ];
    let sub: CabinetModel = serde_json::from_value(json!({
        "id": "sub", "name": "sub", "kind": "subwoofer", "width": 1000.0, "height": 600.0, "depth": 800.0,
        "massKg": 80.0, "bandHz": [30.0, 100.0], "coverageHorizontalDeg": 360.0, "coverageVerticalDeg": 360.0
    }))
    .unwrap();
    let (speakers, cabinets) = ([asset!("pieces/sa303/speakers/sa303-isophase.json"), asset!("pieces/sa303/speakers/sa303-cca.json")], [sub]);
    run(&PredictionContext {
        clusters: &clusters,
        speakers: &speakers,
        bumpers: &[asset!("pieces/sa303/bumpers/sa303-bumper.json")],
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

fn array(id: &str, cluster: &str, x: f64, y: f64) -> Value {
    json!({
        "id": id, "name": id, "clusterId": cluster, "x": x, "y": y, "bumperHeight": null,
        "azimuthDeg": 0.0, "gainDb": 0.0, "enabled": true
    })
}

/// Des subs à la face, et un public de 90 m.
fn scene(arrays: Value) -> Scene {
    serde_json::from_value(json!({
        "id": "s", "name": "s",
        "atmosphere": { "temperatureC": 20.0, "humidityPct": 50.0, "pressureKpa": 101.325 },
        "arrays": arrays,
        "cabinets": [{
            "id": "subs", "name": "subs", "modelId": "sub", "x": 0.0, "y": 0.0, "z": 0.0, "azimuthDeg": 0.0,
            "tiltDeg": 0.0, "gainDb": 0.0, "delayMs": 0.0, "inverted": false, "enabled": true
        }],
        "surfaces": [{
            "id": "public", "name": "public", "role": "audience", "x": 6.0, "y": 0.0, "z": 0.0,
            "azimuthDeg": 0.0, "inclineDeg": 0.0, "length": 90.0, "frontWidth": 20.0,
            "rearWidth": 20.0, "earHeight": 1.7, "enabled": true, "maxRelativeDb": null,
            "targetLevelsDba": null
        }],
        "target": { "groupId": "techno", "levelDba": 100.0, "referenceM": 20.0, "dropPerDoublingDb": 6.0 }
    }))
    .unwrap()
}

fn gains(s: &Scene) -> Vec<GainProposal> {
    with(|ctx| propose(&resolve(s, ctx).sound)).unwrap()
}

/// Écart moyen à la cible sur l'axe entre deux distances, à une constante près.
fn above_target(s: &Scene, from: usize, to: usize) -> f64 {
    let gap = |x: usize| {
        let r = with(|ctx| point_response(&resolve(s, ctx).sound, [x as f64, 2.0, 1.7].into(), Some("public"), None)).unwrap();
        let target = r.target_db.unwrap();
        let used: Vec<f64> = (0..target.len())
            .filter(|&i| (1000.0..=4000.0).contains(&r.frequencies_hz[i]))
            .map(|i| r.levels_db[i] - target[i])
            .collect();
        used.iter().sum::<f64>() / used.len() as f64
    };
    (from..to).map(gap).sum::<f64>() / (to - from) as f64
}

#[test]
fn left_and_right_get_the_same_gain() {
    let g = gains(&scene(json!([array("l", MAIN, 0.0, 7.0), array("r", MAIN, 0.0, -7.0)])));
    println!("{g:?}");
    // Le sub n'est pas une source à régler.
    assert_eq!(g.len(), 2);
    assert_eq!((g[0].status, g[0].gain_db), (GainStatus::Reference, Some(0.0)));
    assert_eq!((g[1].status, g[1].gain_db), (GainStatus::Proposed, Some(0.0)));
}

#[test]
fn a_delay_joins_the_target_of_its_own_zone() {
    let mut s = scene(json!([array("main", DELAY, 0.0, 0.0), array("delay", DELAY, 50.0, 0.0)]));
    let g = gains(&s);
    println!("{g:?}");
    // Le rappel couvre plus de public, mais c'est la façade qui commande.
    let (reference, set) = (0, 1);
    assert_eq!(g[reference].status, GainStatus::Reference);
    assert_eq!(g[set].status, GainStatus::Proposed);
    assert!(g[set].gain_db.unwrap() < -3.0);
    let gap = |s: &Scene| (above_target(s, 60, 90) - above_target(s, 12, 48)).abs();
    let before = gap(&s);
    s.arrays[set].gain_db = g[set].gain_db.unwrap();
    println!("écart entre zones {before:.1} → {:.1} dB", gap(&s));
    assert!(gap(&s) < before && gap(&s) < 2.0);

    // La proposition ne dépend pas du gain déjà réglé, et suit la référence.
    assert_eq!(gains(&s)[set].gain_db, g[set].gain_db);
    s.arrays[reference].gain_db += 4.0;
    assert_eq!(gains(&s)[set].gain_db, g[set].gain_db.map(|v| v + 4.0));
}

#[test]
fn a_source_that_adds_nothing_is_not_given_a_gain() {
    let g = gains(&scene(json!([array("a", MAIN, 0.0, 0.0), array("b", MAIN, -400.0, 0.0)])));
    assert_eq!((g[1].status, g[1].gain_db), (GainStatus::NoZone, None));
}

#[test]
fn without_a_target_nothing_is_proposed() {
    let mut s = scene(json!([array("a", MAIN, 0.0, 0.0)]));
    s.target = None;
    assert!(gains(&s).is_empty());
}

/// Des sidefills à côté de la façade : appliquer le gain, laisser l'autofilter
/// se recalculer, et la proposition ne doit plus bouger.
#[test]
fn applying_the_proposal_settles_even_with_the_autofilter_and_shared_zones() {
    for (cluster, y, azimuth) in [(DELAY, 12.0, 45.0), (MAIN, 12.0, 30.0), (DELAY, 9.0, 80.0)] {
        let mut s = scene(json!([
            array("l", MAIN, 0.0, 7.0), array("r", MAIN, 0.0, -7.0),
            array("side l", cluster, 0.0, y), array("side r", cluster, 0.0, -y)
        ]));
        (s.arrays[2].azimuth_deg, s.arrays[3].azimuth_deg) = (azimuth, -azimuth);
        (s.surfaces[0].front_width, s.surfaces[0].rear_width) = (40.0, 40.0);
        s.surfaces[0].length = 50.0;
        s.autofilter.enabled = true;
        let first = gains(&s);
        println!("{azimuth}° : {first:?}");
        for (a, g) in s.arrays.iter_mut().zip(&first) {
            a.gain_db = g.gain_db.unwrap_or(a.gain_db);
        }
        for (a, b) in first.iter().zip(gains(&s)) {
            assert_eq!((a.status, a.gain_db), (b.status, b.gain_db));
            assert!(a.gain_db.is_none_or(|g| g.abs() < 12.0));
        }
        // Gauche et droite reçoivent le même réglage.
        let side = |i: usize| first[i].gain_db.unwrap_or(0.0);
        assert!((side(2) - side(3)).abs() <= 1.0);
    }
}
