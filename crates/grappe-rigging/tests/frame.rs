//! Export « cadre » (`grappe_rigging::frame`) : équilibre de chaque boîte,
//! positions des goupilles et convention de signe, sur le catalogue livré.

use grappe_rigging::bumper::{BumperBarModel, BumperModel};
use grappe_rigging::cluster::{Cluster, Compartment, JointSetting, RiggingRequest, RiggingSupport};
use grappe_rigging::frame::{
    crown_pin_name, frame_batch_clusters, frame_export, write_frame_batch_jsonl, FrameBatchSpec, FrameBox,
};
use grappe_rigging::settings::{AxisMapping, Settings};
use grappe_rigging::speaker::RiggedSpeaker;

fn settings() -> Settings {
    Settings {
        safety_factor: 4.0,
        dynamic_factor: 1.3,
        gravity: 9.80665,
        share_per_flank: 0.5,
        axis_mapping: AxisMapping { tool_x: "X".into(), tool_y: "-Y".into() },
        pull_back_tolerance_deg: 10.0,
    }
}

fn speakers() -> Vec<RiggedSpeaker> {
    vec![
        serde_json::from_str(include_str!("../../../src-tauri/assets/speakers/sa303-cca.json")).unwrap(),
        serde_json::from_str(include_str!("../../../src-tauri/assets/speakers/sa303-isophase.json")).unwrap(),
    ]
}

fn bumper() -> BumperModel {
    serde_json::from_str(include_str!("../../../src-tauri/assets/bumpers/sa303-bumper.json")).unwrap()
}

fn bar() -> BumperBarModel {
    serde_json::from_str(include_str!("../../../src-tauri/assets/bumper-bars/sa303-bumper-bar.json")).unwrap()
}

fn cluster(compartment: Compartment, splays: &[f64], tilt: Option<f64>, support: RiggingSupport) -> Cluster {
    Cluster {
        id: "t".into(),
        name: "t".into(),
        speaker_model_ids: vec!["sa303-isophase".into(); splays.len() + 1],
        compartment,
        joints: splays.iter().map(|&splay| JointSetting { splay }).collect(),
        imposed_tilt: tilt,
        pull_back_angle: None,
        pull_back_enabled: false,
        manual_pull_back_tension_n: None,
        rigging: RiggingRequest { support, points: 1, bar_mount_index: None },
        bumper_model_id: "sa303-bumper".into(),
        bumper_height: 0.0,
    }
}

fn export(c: &Cluster) -> Vec<FrameBox> {
    frame_export(&speakers(), c, &settings(), &bumper(), &[bar()]).unwrap_or_else(|e| panic!("{}", e.reason))
}

fn norm(v: [f64; 2]) -> f64 {
    v[0].hypot(v[1])
}

/// Équilibre de la boîte : efforts des deux flancs = masse × accélération,
/// moments nuls autour du CdG, à 1e-6 relatif.
fn assert_balanced(b: &FrameBox) {
    let inertia = b.box_mass_kg * norm(b.acceleration) / 1000.0;
    let r = &b.residuals;
    assert!(norm(r.sum_f) < 1e-6 * inertia, "{} boîte {} : ΣF {:?}", b.config, b.box_index, r.sum_f);
    // Bras de référence : 1 m, l'ordre de grandeur de la boîte.
    assert!(r.sum_m.abs() < 1e-6 * inertia * 1000.0, "{} boîte {} : ΣM {}", b.config, b.box_index, r.sum_m);
}

#[test]
fn flown_stack_bar_and_pull_back_boxes_are_balanced() {
    let mut cases = vec![
        cluster(Compartment::Flown, &[], None, RiggingSupport::Bumper),
        cluster(Compartment::Flown, &[2.0, 10.5, 20.0, 0.0, 3.0], None, RiggingSupport::Bumper),
        cluster(Compartment::Flown, &[1.0, 2.0, 3.0, 4.0, 5.0], None, RiggingSupport::Bar),
        cluster(Compartment::Stacked, &[0.0, 5.0, 10.5], Some(-5.0), RiggingSupport::Auto),
        cluster(Compartment::Stacked, &[], Some(0.0), RiggingSupport::Auto),
    ];
    let mut pull_back = cluster(Compartment::Flown, &[1.0, 2.0, 3.0, 5.0, 10.5, 10.5], Some(8.0), RiggingSupport::Bumper);
    pull_back.pull_back_enabled = true;
    cases.push(pull_back);
    let mut two_points = cluster(Compartment::Flown, &[2.0, 4.0, 5.0], Some(-1.0), RiggingSupport::Bar);
    two_points.rigging.points = 2;
    cases.push(two_points);
    for c in &cases {
        let boxes = export(c);
        if c.pull_back_enabled {
            assert!(boxes[0].pull_back_n > 0.0);
            assert!(boxes.last().unwrap().pins.contains_key("pull_back"));
        }
        for b in &boxes {
            assert_balanced(b);
        }
    }
}

/// Goupilles du tableau de la spec, repère de la boîte, à 0,01 mm.
#[test]
fn pin_positions_match_the_model_table() {
    let boxes = export(&cluster(Compartment::Flown, &[3.0, 3.0], None, RiggingSupport::Bumper));
    let (hx, hy) = (-338.433, 257.127);
    let polar = |r: f64, a: f64| [hx + r * a.to_radians().cos(), hy + r * a.to_radians().sin()];
    let expected = [
        ("pivot_top", [hx, hy]),
        ("pivot_bottom", [hx, -hy]),
        ("anchor", polar(680.0, -13.0)),
        ("latch", polar(710.845, -20.8453)),
    ];
    let middle = &boxes[1];
    for (name, want) in expected {
        let got = middle.pins[name].pos_mm;
        assert!(
            (got[0] - want[0]).abs() < 0.01 && (got[1] - want[1]).abs() < 0.01,
            "{name} : {got:?} ≠ {want:?}"
        );
    }
    // Trou de splay : nommé comme dans Fusion.
    assert!(middle.pins.contains_key("s3"));
    assert_eq!(crown_pin_name(10.5), "s10.5");
    assert_eq!(crown_pin_name(0.0), "s0");
}

/// Boîte seule au bumper : ses seules goupilles actives sont pivot_top,
/// anchor et latch, et leurs efforts (deux flancs) valent masse ×
/// accélération — vers le haut du monde, pour tenir la boîte.
#[test]
fn single_box_sign_convention() {
    let boxes = export(&cluster(Compartment::Flown, &[], None, RiggingSupport::Bumper));
    let b = &boxes[0];
    let mut names: Vec<&str> = b.pins.keys().map(String::as_str).collect();
    names.sort();
    assert_eq!(names, ["anchor", "latch", "pivot_top"]);
    let sum = b.pins.values().fold([0.0, 0.0], |s, p| [s[0] + p.force_n[0], s[1] + p.force_n[1]]);
    let both = [sum[0] / b.flank_share, sum[1] / b.flank_share];
    let m_a = [b.box_mass_kg * b.acceleration[0] / 1000.0, b.box_mass_kg * b.acceleration[1] / 1000.0];
    for k in 0..2 {
        assert!((both[k] - m_a[k]).abs() < 1e-6 * norm(m_a), "{both:?} ≠ {m_a:?}");
    }
    // Le poids, dynamisé : 83,695 × 9,80665 × 1,3.
    assert!((norm(both) - 83.695 * 9.80665 * 1.3).abs() < 1e-6);
    // Et dirigé vers le haut du monde : la boîte est tenue.
    let up = b.tilt_deg.to_radians();
    assert!(both[0] * up.sin() + both[1] * up.cos() > 0.0);
}

/// Bas de grappe suspendue : ni pivot_bottom ni trou de splay. Stack :
/// l'inverse, la boîte du haut n'a ni pivot_top ni paire.
#[test]
fn end_boxes_have_the_right_pins() {
    let flown = export(&cluster(Compartment::Flown, &[2.0, 10.5], None, RiggingSupport::Bumper));
    let last = flown.last().unwrap();
    assert!(!last.pins.contains_key("pivot_bottom"));
    assert!(!last.pins.keys().any(|k| k.starts_with('s')));
    assert!(flown[1].pins.contains_key("s10.5"));
    assert_eq!(flown[1].splay_above, Some(2.0));
    assert_eq!(flown[1].splay_below, Some(10.5));

    let stack = export(&cluster(Compartment::Stacked, &[2.0, 10.5], Some(0.0), RiggingSupport::Auto));
    let top = &stack[0];
    assert!(!top.pins.contains_key("pivot_top") && !top.pins.contains_key("anchor"));
    assert!(stack.last().unwrap().pins.contains_key("bumper_front"));
}

/// Lot réduit : chaque ligne JSON se relit, chaque configuration a un nom
/// unique, chaque boîte est en équilibre, et tous les modes sont présents.
#[test]
fn batch_writes_one_balanced_line_per_box() {
    let spec = FrameBatchSpec {
        flown_sizes: vec![1, 3],
        pair_tilts: vec![0.0],
        pull_back_tilts: vec![10.0],
        stack_sizes: vec![2],
        stack_tilts: vec![0.0],
        ..FrameBatchSpec::new("sa303-isophase", "sa303-bumper")
    };
    let clusters = frame_batch_clusters(&spec, &speakers(), &bumper(), &[bar()]).unwrap();
    let mut names: Vec<&str> = clusters.iter().map(|c| c.name.as_str()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), clusters.len(), "noms de configuration uniques");
    // 1 point : les 6 trous du bumper et les 21 trous de chacun des 4 montages.
    assert_eq!(clusters.iter().filter(|c| c.name.starts_with("flown 1u") && c.name.contains("1pt")).count(), 6 + 4 * 21);

    let mut out = Vec::new();
    let summary = write_frame_batch_jsonl(&spec, &speakers(), &settings(), &bumper(), &[bar()], &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    let mut modes = std::collections::BTreeSet::new();
    let mut lines = 0;
    for line in text.lines() {
        let v: serde_json::Value = serde_json::from_str(line).unwrap();
        lines += 1;
        modes.insert(format!("{}{}", v["mode"], if v["pullBackN"].as_f64().unwrap() > 0.0 { "+pb" } else { "" }));
        let mass = v["boxMassKg"].as_f64().unwrap();
        let a = &v["acceleration"];
        let inertia = mass * a[0].as_f64().unwrap().hypot(a[1].as_f64().unwrap()) / 1000.0;
        let r = &v["residuals"];
        assert!(r["sumF"][0].as_f64().unwrap().hypot(r["sumF"][1].as_f64().unwrap()) < 1e-6 * inertia);
        assert!(r["sumM"].as_f64().unwrap().abs() < 1e-3 * inertia);
    }
    assert_eq!(lines, summary.boxes);
    assert_eq!(summary.configs + summary.skipped.len(), clusters.len());
    assert!(modes.contains("\"flown\"") && modes.contains("\"flown\"+pb") && modes.contains("\"stacked\""), "{modes:?}");
}
