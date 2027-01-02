//! L'autofilter : les FIR font ce qu'ils annoncent, le grave n'est pas touché,
//! et un plafond déclaré tenu l'est vraiment sur la carte.

mod common;

use glam::DVec3;
use grappe_acoustics::air::Atmosphere;
use grappe_acoustics::autofilter::{compute, export, AutofilterResult};
use grappe_acoustics::scene::{AutofilterSettings, SceneTarget, Surface, SurfaceRole};
use grappe_acoustics::{point_response, BalloonLibrary, BandSelection, TargetGroup};
use grappe_core::prediction::{predict, resolve, PredictionContext};
use grappe_core::scene::{PlacedArray, Scene};
use grappe_rigging::bumper::{BumperBarModel, BumperModel};
use grappe_rigging::cluster::Cluster;
use grappe_rigging::settings::Settings;
use grappe_core::speaker::SpeakerModel;

macro_rules! asset {
    ($path:literal) => {
        serde_json::from_str(include_str!(concat!("../../../", $path))).unwrap()
    };
}

static NO_SHAPES: std::sync::OnceLock<grappe_core::shape::ShapeLibrary> = std::sync::OnceLock::new();

struct Catalog {
    speakers: Vec<SpeakerModel>,
    bumpers: Vec<BumperModel>,
    bars: Vec<BumperBarModel>,
    clusters: Vec<Cluster>,
    settings: Settings,
    targets: Vec<TargetGroup>,
    balloons: BalloonLibrary,
}

impl Catalog {
    fn new() -> Self {
        let cluster: Cluster = serde_json::from_value(serde_json::json!({
            "id": "c", "name": "12 isophases",
            "speakerModelIds": (vec!["sa303-isophase"; 12]),
            "compartment": "flown",
            "joints": ([0, 0, 1, 1, 1, 2, 2, 3, 4, 5, 5]
                .map(|s| serde_json::json!({ "splay": f64::from(s) })).to_vec()),
            "imposedTilt": 0.0, "pullBackAngle": null, "pullBackEnabled": false,
            "manualPullBackTensionN": null,
            "rigging": { "support": "auto", "points": 1, "barMountIndex": null },
            "bumperModelId": "sa303-bumper", "bumperHeight": 9500.0
        }))
        .unwrap();
        let speakers: Vec<SpeakerModel> = vec![asset!("pieces/sa303/speakers/sa303-isophase.json"), asset!("pieces/sa303/speakers/sa303-cca.json")];
        Self {
            balloons: common::balloons(&speakers, &[]),
            speakers,
            bumpers: vec![asset!("pieces/sa303/bumpers/sa303-bumper.json")],
            bars: vec![asset!("pieces/sa303/bumper-bars/sa303-bumper-bar.json")],
            clusters: vec![cluster],
            settings: Settings::default(),
            targets: vec![asset!("src-tauri/assets/targets/techno.json")],
        }
    }
    fn ctx(&self) -> PredictionContext<'_> {
        PredictionContext {
            clusters: &self.clusters,
            speakers: &self.speakers,
            bumpers: &self.bumpers,
            bumper_bars: &self.bars,
            settings: &self.settings,
            targets: &self.targets,
            cabinets: &[],
            balloons: &self.balloons,
            materials: &[],
            shapes: NO_SHAPES.get_or_init(Default::default),
            waves: None,
        }
    }
}

fn surface(id: &str, role: SurfaceRole, x: f64, z: f64, incline: f64, length: f64) -> Surface {
    Surface {
        id: id.into(), name: id.into(), role, x, y: 0.0, z,
        azimuth_deg: 0.0, incline_deg: incline, length, front_width: 20.0, rear_width: 20.0,
        ear_height: if incline > 60.0 { 0.0 } else { 1.7 },
        enabled: true, max_relative_db: None, target_levels_dba: None,
    }
}

fn scene() -> Scene {
    Scene {
        ground_material_id: None, waves: false,
        clusters: vec![],
        equipment: Default::default(),
        layers: Vec::new(),
        mics: Vec::new(),
        scenery: Vec::new(),
        id: "s".into(), name: "s".into(), atmosphere: Atmosphere::default(), phase: Default::default(),
        arrays: vec![PlacedArray {
            id: "a".into(), name: "a".into(), cluster_id: "c".into(), x: 0.0, y: 0.0,
            bumper_height: None, azimuth_deg: 0.0, gain_db: 0.0, matrix: Default::default(), delay_ms: 0.0, inverted: false, enabled: true,
        }],
        cabinets: vec![],
        surfaces: vec![surface("public", SurfaceRole::Audience, 8.0, 0.0, 0.0, 60.0)],
        autofilter: AutofilterSettings::default(), target: None,
    }
}

fn run(s: &Scene) -> AutofilterResult {
    compute(&resolve(s, &Catalog::new().ctx()).sound).unwrap()
}

fn db(g: f64) -> f64 {
    20.0 * g.abs().log10()
}

#[test]
fn filters_even_out_the_audience_without_ever_boosting() {
    let r = run(&scene());
    println!(
        "σ {:.2} → {:.2} dB, niveau {:.2} dB", r.std_before_db, r.std_after_db, r.level_change_db
    );
    for g in &r.filters.arrays[0].gains_db {
        println!("{}", g.iter().map(|v| format!("{v:5.1}")).collect::<String>());
    }
    assert!(r.std_after_db < 0.8 * r.std_before_db, "{} → {}", r.std_before_db, r.std_after_db);
    assert!(r.level_change_db > -4.0, "{}", r.level_change_db);
    for g in r.filters.arrays[0].gains_db.iter().flatten() {
        assert!((-6.0..=0.0).contains(g), "{g}");
    }
}

#[test]
fn nothing_moves_well_below_the_lowest_fir_frequency() {
    let r = run(&scene());
    assert_eq!(r.start_hz, 600.0);
    let firs = r.filters.firs("a", 12, &scene().autofilter).unwrap();
    for (i, h) in firs.iter().enumerate() {
        for f in [100.0, 200.0, 300.0, 400.0] {
            assert!(db(h.gain_at(f)).abs() < 0.5, "boîte {i} à {f} Hz : {:.2} dB", db(h.gain_at(f)));
        }
    }
}

#[test]
fn a_reachable_cap_is_held_on_the_full_map() {
    // Un mur au fond, plus haut que le public : seules les boîtes du haut le voient.
    let mut s = scene();
    let mut wall = surface("mur", SurfaceRole::Wall, 69.0, 4.0, 90.0, 6.0);
    wall.max_relative_db = Some(-3.0);
    s.surfaces.push(wall);
    s.autofilter.max_attenuation_db = 12.0;
    let c = Catalog::new();
    let peak = |r: &grappe_core::prediction::PredictionResult| {
        r.maps.surfaces[1].stats.as_ref().unwrap().max_db - r.maps.reference_db.unwrap()
    };
    let r = compute(&resolve(&s, &c.ctx()).sound).unwrap();
    println!("{:?}", r.caps);
    let mut raw_over = f64::NEG_INFINITY;
    for f in [1250.0, 2000.0, 4000.0, 8000.0] {
        let band = BandSelection::ThirdOctave { frequency_hz: f };
        let raw = predict(&s, band, 0.5, None, None, &c.ctx()).unwrap();
        let filtered = predict(&s, band, 0.5, None, Some(&r.filters), &c.ctx()).unwrap();
        println!("{f} Hz : {:.1} → {:.1} dB", peak(&raw), peak(&filtered));
        raw_over = raw_over.max(peak(&raw) + 3.0);
        // Le bilan et la carte disent la même chose, à la grille près.
        assert!(peak(&filtered) + 3.0 <= r.caps[0].controlled.db + 0.3, "{f} Hz");
    }
    assert!(raw_over > 1.0, "le cas doit violer le plafond sans filtre : {raw_over:.1}");
    assert!(r.caps[0].controlled.db <= 0.0, "{:?}", r.caps[0]);
}

#[test]
fn an_impossible_cap_is_reported_not_hidden() {
    let mut s = scene();
    // Le même endroit que le public, 20 dB plus bas : aucun filtre n'y arrive.
    let mut zone = surface("zone", SurfaceRole::Avoid, 30.0, 0.0, 0.0, 10.0);
    zone.max_relative_db = Some(-20.0);
    s.surfaces.push(zone);
    let r = run(&s);
    assert!(r.caps[0].controlled.db > 5.0, "{:?}", r.caps[0]);
    assert!(r.caps[0].below.db > 5.0, "{:?}", r.caps[0]);
}

#[test]
fn boxes_on_one_channel_share_their_filter() {
    let mut s = scene();
    s.autofilter.boxes_per_channel = 3;
    let g = run(&s).filters.arrays.remove(0).gains_db;
    for group in g.chunks(3) {
        assert!(group.iter().all(|x| *x == group[0]));
    }
    assert_ne!(g[0], g[11]);
}

#[test]
fn filters_of_another_composition_are_not_applied() {
    let c = Catalog::new();
    let s = scene();
    let mut filters = run(&s).filters;
    filters.arrays[0].gains_db.pop();
    let band = BandSelection::ThirdOctave { frequency_hz: 4000.0 };
    let raw = predict(&s, band, 2.0, None, None, &c.ctx()).unwrap();
    let r = predict(&s, band, 2.0, None, Some(&filters), &c.ctx()).unwrap();
    assert_eq!(raw.maps.surfaces[0].levels_db, r.maps.surfaces[0].levels_db);
}

#[test]
fn missing_audience_or_bad_settings_are_refused() {
    let c = Catalog::new();
    let mut s = scene();
    s.surfaces[0].role = SurfaceRole::Wall;
    assert!(compute(&resolve(&s, &c.ctx()).sound).is_err());
    let mut s = scene();
    s.autofilter.boxes_per_channel = 0;
    assert!(compute(&resolve(&s, &c.ctx()).sound).is_err());
}

#[test]
fn scenes_saved_before_the_autofilter_still_open() {
    let mut v = serde_json::to_value(scene()).unwrap();
    v.as_object_mut().unwrap().remove("autofilter");
    v["surfaces"][0].as_object_mut().unwrap().remove("maxRelativeDb");
    let s: Scene = serde_json::from_value(v).unwrap();
    assert!(!s.autofilter.enabled && s.surfaces[0].max_relative_db.is_none());
}

/// Un projet d'avant portait une pente, ignorée, et le raccord de son enceinte : ses FIR agissent au même endroit.
#[test]
fn a_saved_crossover_becomes_the_lowest_fir_frequency() {
    let read = |v: serde_json::Value| serde_json::from_value::<AutofilterSettings>(v).unwrap();
    let old = read(serde_json::json!({"enabled": true, "crossoverHz": 500.0, "maxAttenuationDb": 9.0, "targetSlopeDb": 1.0, "boxesPerChannel": 2}));
    let kept = AutofilterSettings { enabled: true, fir_min_hz: 750.0, max_attenuation_db: 9.0, boxes_per_channel: 2, ..Default::default() };
    assert_eq!(old, kept);
    let new = AutofilterSettings { fir_min_hz: 300.0, taps: 1024, sample_rate_hz: 48_000.0, ..kept };
    assert_eq!(read(serde_json::to_value(new).unwrap()), new);
}

/// Un FIR plus long descend plus bas : à Fmin 200 Hz, il suit mieux ses gains.
#[test]
fn more_taps_reach_lower() {
    let bands = [100.0, 200.0, 250.0, 315.0, 400.0, 16_000.0];
    let gains = [0.0, 0.0, -2.0, -4.0, -6.0, -6.0];
    let miss = |taps: usize| {
        let h = grappe_acoustics::fir::Fir::design(&bands, &gains, 48_000.0, taps);
        bands.iter().zip(gains).map(|(f, g)| (db(h.gain_at(*f)) - g).abs()).fold(0.0, f64::max)
    };
    assert!(miss(4096) < 0.2 && miss(256) > 1.0, "{} {}", miss(4096), miss(256));
}

/// Le calcul suit l'édition en direct : `--nocapture` en donne la durée.
#[test]
fn timing() {
    let mut s = scene();
    let mut second = s.arrays[0].clone();
    second.id = "b".into();
    second.y = 14.0;
    s.arrays.push(second);
    let t = std::time::Instant::now();
    run(&s);
    println!("24 boîtes : {:?}", t.elapsed());
}

#[test]
fn export_writes_one_file_per_channel_and_the_common_delay() {
    let c = Catalog::new();
    let mut s = scene();
    s.name = "Été / 1".into();
    s.arrays[0].name = "../Gauche".into();
    s.autofilter.boxes_per_channel = 4;
    let filters = run(&s).filters;
    let files = export(&resolve(&s, &c.ctx()).sound, &filters).unwrap();
    let names: Vec<_> = files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names, [
        "01_Gauche_boites-01-04.txt", "01_Gauche_boites-05-08.txt",
        "01_Gauche_boites-09-12.txt", "LISEZMOI.txt",
    ]);
    let taps: Vec<f64> = files[0].1.lines().map(|l| l.parse().unwrap()).collect();
    assert_eq!((taps.len(), taps[511]), (512, 0.0));
    assert!(files[3].1.contains("255 echantillons (2.656 ms)"), "{}", files[3].1);

    let mut stale = filters.clone();
    stale.arrays[0].gains_db.pop();
    assert!(export(&resolve(&s, &c.ctx()).sound, &stale).is_err());
    s.autofilter.sample_rate_hz = 50_000.0;
    assert!(export(&resolve(&s, &c.ctx()).sound, &filters).is_err());
    (s.autofilter.sample_rate_hz, s.autofilter.taps) = (48_000.0, 1023);
    let files = export(&resolve(&s, &c.ctx()).sound, &filters).unwrap();
    assert_eq!(files[0].1.lines().count(), 1023);
    assert!(files[3].1.contains("511 echantillons (10.646 ms)"), "{}", files[3].1);
}

fn techno(level_dba: f64) -> Option<SceneTarget> {
    Some(SceneTarget {
        group_id: "techno".into(), level_dba, reference_m: 20.0, drop_per_doubling_db: 6.0,
    })
}

#[test]
fn imposed_levels_win_over_the_distance() {
    let c = Catalog::new();
    let mut s = scene();
    s.target = techno(102.0);
    s.surfaces[0].target_levels_dba = Some([106.0, 98.0]);
    let band = BandSelection::ThirdOctave { frequency_hz: 2000.0 };
    let r = predict(&s, band, 1.0, None, None, &c.ctx()).unwrap();
    assert_eq!(r.maps.surfaces[0].target.as_ref().unwrap().edges_dba, [106.0, 98.0]);
    compute(&resolve(&s, &c.ctx()).sound).unwrap();
}

#[test]
fn filters_get_closer_to_the_target_and_the_common_eq_closes_the_gap() {
    let c = Catalog::new();
    for (drop, name) in [(6.0, "6 dB"), (3.0, "3 dB")] {
        let mut s = scene();
        s.target = techno(102.0);
        s.target.as_mut().unwrap().drop_per_doubling_db = drop;
        let r = run(&s);
        let t = r.target.unwrap();
        println!("{name} : {t:?} niveau {:.1}", r.level_change_db);
        println!("{:.1?}", r.filters.common_db);
        assert!(t.error_after_db < 0.9 * t.error_before_db, "{t:?}");
        assert!(r.filters.common_db.iter().all(|g| *g <= 6.0));

        // Bilan et carte concordent, et la moyenne du public tombe sur la cible.
        let band = BandSelection::ThirdOctave { frequency_hz: 2000.0 };
        let map = predict(&s, band, 0.5, None, Some(&r.filters), &c.ctx()).unwrap();
        let raw = predict(&s, band, 0.5, None, None, &c.ctx()).unwrap();
        let error = |m: &grappe_core::prediction::PredictionResult| {
            m.maps.surfaces[0].target.as_ref().unwrap().error_db.unwrap()
        };
        assert!(error(&map) < error(&raw), "{} {}", error(&map), error(&raw));
        let points = &map.maps.surfaces[0];
        let mut gap = 0.0;
        for x in [12.0, 20.0, 30.0, 45.0, 60.0] {
            let p = DVec3::new(x, 3.0, 1.7);
            let at = point_response(&resolve(&s, &c.ctx()).sound, p, Some("public"), Some(&r.filters)).unwrap();
            let i = at.frequencies_hz.iter().position(|f| *f == 2000.0).unwrap();
            gap += (at.levels_db[i] + t.level_offset_db - at.target_db.unwrap()[i]) / 5.0;
        }
        assert!(gap.abs() < 2.0, "écart moyen {gap:.1} dB, {} points", points.levels_db.len());
    }
}

#[test]
fn the_target_spares_the_long_throw_boxes() {
    // Une seule courbe : la cible perd 6 dB par doublement dans tout le spectre,
    // bien plus que la grappe. La suivre à la lettre briderait le haut.
    let mut c = Catalog::new();
    c.targets[0].curves.truncate(1);
    let mut s = scene();
    s.target = techno(102.0);
    let r = compute(&resolve(&s, &c.ctx()).sound).unwrap();
    // Boîtes du haut, de 2 à 8 kHz.
    let gains = &r.filters.arrays[0].gains_db[2..6];
    let top = gains.iter().map(|g| g[13..20].iter().sum::<f64>() / 7.0).sum::<f64>() / 4.0;
    println!("{:.1} dB, haut {top:.1} | {:?}", r.level_change_db, r.target);
    assert!(top > -1.0 && r.level_change_db > -2.0);
    let t = r.target.unwrap();
    assert!(t.error_after_db < 0.7 * t.error_before_db, "{t:?}");
}

/// « Même équilibre à chaque place » et « Subs au pied » ont été retirées : les
/// scènes qui les portent s'ouvrent, sans elles.
#[test]
fn scenes_with_removed_options_still_open() {
    let mut s = scene();
    s.target = techno(102.0);
    let mut v = serde_json::to_value(&s).unwrap();
    v["target"]["strict"] = true.into();
    v["arrays"][0]["subs"] = false.into();
    let read: Scene = serde_json::from_value(v).unwrap();
    assert_eq!(serde_json::to_value(&read).unwrap(), serde_json::to_value(&s).unwrap());
}

#[test]
fn the_front_rows_are_not_sacrificed_and_the_gap_is_reported() {
    let mut c = Catalog::new();
    c.targets[0].curves.truncate(1);
    let mut s = scene();
    s.target = techno(102.0);
    let r = compute(&resolve(&s, &c.ctx()).sound).unwrap();
    // Le bilan parle bien des premiers rangs : la carte dit la même chose.
    let mut front = 0.0;
    let mut raw_front = 0.0;
    let bands = [1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0, 8000.0, 10_000.0, 12_500.0];
    for f in bands {
        for (filters, sum) in [(None, &mut raw_front), (Some(&r.filters), &mut front)] {
            let band = BandSelection::ThirdOctave { frequency_hz: f };
            let m = predict(&s, band, 0.5, None, filters, &c.ctx()).unwrap();
            let q = &m.maps.surfaces[0];
            let n = q.columns * (q.rows / 10);
            let e = &q.target.as_ref().unwrap().errors_db[..n];
            *sum += e.iter().sum::<f64>() / n as f64 / bands.len() as f64;
        }
    }
    println!("devant {raw_front:.1} → {front:.1} dB, bilan {:?}", r.target);
    assert!(front.abs() < 0.75 * raw_front.abs());
    assert!((front - r.target.unwrap().near_error_db).abs() < 0.6);
}

#[test]
fn a_deleted_target_is_reported() {
    let mut s = scene();
    s.target = techno(102.0);
    s.target.as_mut().unwrap().group_id = "disparue".into();
    let c = Catalog::new();
    assert!(compute(&resolve(&s, &c.ctx()).sound).unwrap_err().contains("introuvable"));
    // La carte, elle, reste calculée.
    assert!(predict(&s, BandSelection::Wide, 2.0, None, None, &c.ctx()).is_ok());
}

/// Le timbre de la cible part dans les FIR : la même correction pour toutes les
/// boîtes, sans jamais amplifier. Les IIR ne gardent que ce qui est sous Fmin.
#[test]
fn exported_firs_carry_the_target_timbre() {
    let c = Catalog::new();
    let mut s = scene();
    s.target = techno(102.0);
    let r = run(&s);
    let t = r.timbre.clone().unwrap();
    println!("{t:?}");
    assert!(t.headroom_db > 0.0 && t.fir_db.iter().all(|g| *g <= 0.0));
    // La carte applique les filtres annoncés, pas la courbe qu'ils approchent.
    let pivot = r.filters.common_db_at(630.0);
    assert!(!t.low.is_empty());
    for f in [100.0, 160.0, 250.0] {
        let sum: f64 = t.low.iter().map(|l| l.filter.response_db(f)).sum();
        assert!((r.filters.common_db_at(f) - pivot - sum).abs() < 1e-9);
    }

    let files = export(&resolve(&s, &c.ctx()).sound, &r.filters).unwrap();
    let plain = r.filters.firs(&s.arrays[0].id, r.filters.arrays[0].gains_db.len(), &s.autofilter).unwrap();
    let db = |g: f64| 20.0 * g.abs().log10();
    let pivot = r.filters.common_db_at(630.0);
    for (file, own) in files.iter().zip(&plain).take(plain.len()) {
        let mut taps: Vec<f64> = file.1.lines().map(|l| l.parse().unwrap()).collect();
        assert_eq!(taps.pop(), Some(0.0));
        let fir = grappe_acoustics::fir::Fir { sample_rate_hz: 96_000.0, taps };
        for f in [100.0, 1000.0, 2000.0, 4000.0, 8000.0] {
            let iir: f64 = t.low.iter().map(|l| l.filter.response_db(f)).sum();
            let shape = if f > 600.0 { r.filters.common_db_at(f) - pivot - iir } else { 0.0 };
            let wanted = db(own.gain_at(f)) + shape - t.headroom_db;
            let got = db(fir.gain_at(f));
            assert!((got - wanted).abs() < 0.7 && got < 0.1, "{f} Hz : {got:.2} pour {wanted:.2}");
        }
    }
    let notice = &files.last().unwrap().1;
    println!("{notice}");
    assert!(notice.contains("SOUS 600 Hz") && notice.contains("b0 "));

    // Sans cible, les FIR sont ceux d'avant.
    s.target = None;
    assert!(run(&s).timbre.is_none());
}
