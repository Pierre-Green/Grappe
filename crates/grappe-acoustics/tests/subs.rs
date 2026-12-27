//! Les montages de subs, jugés sur ce qu'ils rayonnent au loin.

mod common;

use glam::DVec3;
use grappe_acoustics::source::{Complex, Pattern, PlacedSource, Radiator};
use grappe_acoustics::subs::{RowShape, SubModule, SubPlace, SubSetup};

const SPEED: f64 = 343.0;
/// Ce dont recule la face d'une caisse retournée, m.
const TURNED_M: f64 = 0.8;

fn setup(module: SubModule, shape: RowShape, count: usize) -> SubSetup {
    SubSetup { module, depth_count: 3, depth_spacing_m: 1.36, balanced: true, shape, count, spacing_m: 1.2, angle_deg: 60.0 }
}

fn places(s: &SubSetup) -> Vec<SubPlace> {
    s.places(TURNED_M, SPEED).unwrap()
}

/// Niveau au loin dans une direction (degrés, positive vers la gauche), dB.
fn toward(s: &SubSetup, f: f64, azimuth_deg: f64) -> f64 {
    let (sin, cos) = azimuth_deg.to_radians().sin_cos();
    let mut sum = Complex::default();
    for p in places(s) {
        let (st, ct) = p.turn_deg.to_radians().sin_cos();
        // Une caisse retournée joue depuis l'autre bout.
        let back = if p.reversed { TURNED_M } else { 0.0 };
        let sign = if p.inverted { -1.0 } else { 1.0 };
        let origin = DVec3::new(p.ahead_m - back * ct, p.left_m - back * st, 0.0);
        let source = PlacedSource {
            origin, center: origin, balloons: common::balloons(Pattern::Omni), forward: DVec3::X, up: DVec3::Z,
            pattern: Pattern::Omni, gain: sign * 10f64.powf(p.gain_db / 20.0), delay_s: p.delay_s, band_hz: None,
        };
        sum.add(Radiator::new(source, f, SPEED, 0.0).pressure(DVec3::new(cos, sin, 0.0) * 5000.0));
    }
    10.0 * sum.norm_sqr().max(1e-30).log10() + 20.0 * 5000f64.log10()
}

fn rejection(s: &SubSetup, f: f64) -> f64 {
    toward(s, f, 0.0) - toward(s, f, 180.0)
}

#[test]
fn an_endfire_adds_fully_to_the_front_at_every_frequency() {
    let s = setup(SubModule::Endfire, RowShape::Line, 1);
    for f in [31.5, 50.0, 63.0, 100.0] {
        assert!((toward(&s, f, 0.0) - 20.0 * 3f64.log10()).abs() < 0.01, "{f} Hz");
    }
    // Quart d'onde entre caisses : à l'arrière, il en reste une sur trois.
    assert!((rejection(&s, SPEED / 4.0 / 1.36) - 9.54).abs() < 0.05);
    // La caisse avant attend les autres ; celle de derrière part la première.
    let delays: Vec<f64> = places(&s).iter().map(|p| p.delay_s * SPEED).collect();
    assert!(delays.iter().zip([2.72, 1.36, 0.0]).all(|(a, b)| (a - b).abs() < 1e-9), "{delays:?}");
}

#[test]
fn a_gradient_cancels_behind_at_every_frequency() {
    let s = setup(SubModule::Gradient, RowShape::Line, 1);
    for f in [31.5, 50.0, 63.0, 80.0] {
        assert!(rejection(&s, f) > 40.0, "{f} Hz : {:.1}", rejection(&s, f));
        // Cardioïde : |sin(k·d)|, soit la somme pleine au quart d'onde.
        let kd = std::f64::consts::TAU * f / SPEED * 1.36;
        assert!((toward(&s, f, 0.0) - 20.0 * (2.0 * kd.sin()).abs().log10()).abs() < 0.01, "{f} Hz");
    }
}

#[test]
fn a_flipped_stack_cancels_behind_when_balanced_only() {
    let s = setup(SubModule::Flipped, RowShape::Line, 1);
    let boxes = places(&s);
    assert_eq!(boxes.iter().map(|p| p.reversed).collect::<Vec<_>>(), [false, true, false]);
    assert!((boxes[0].gain_db + 6.02).abs() < 0.01 && boxes[1].gain_db == 0.0 && boxes[1].inverted);
    assert!(rejection(&s, 63.0) > 40.0);
    let even = SubSetup { balanced: false, ..s };
    assert!(places(&even).iter().all(|p| p.gain_db == 0.0));
    let left = rejection(&even, 63.0);
    assert!((5.0..12.0).contains(&left), "{left:.1} dB");
    // Rien n'est jamais amplifié.
    for depth_count in 2..=8 {
        let s = SubSetup { depth_count, ..s };
        assert!(places(&s).iter().all(|p| p.gain_db <= 0.0));
        assert!(rejection(&s, 63.0) > 40.0, "{depth_count} caisses");
    }
}

#[test]
fn a_line_narrows_and_both_arcs_open_it_again() {
    let drop = |shape| {
        let s = setup(SubModule::Single, shape, 8);
        toward(&s, 80.0, 0.0) - toward(&s, 80.0, 25.0)
    };
    // Valeurs d'un calcul à part, monopôle par monopôle.
    for (shape, expected) in [(RowShape::Line, 24.8), (RowShape::Arc, 7.9), (RowShape::VirtualArc, 6.65)] {
        assert!((drop(shape) - expected).abs() < 0.15, "{shape:?} : {:.2} dB à 25°", drop(shape));
    }
}

/// Les retards d'un arc virtuel sont les reculs d'un arc physique de même corde.
#[test]
fn a_virtual_arc_delays_what_a_real_one_moves_back() {
    for count in [2, 5, 8] {
        let s = setup(SubModule::Single, RowShape::VirtualArc, count);
        let all = places(&s);
        let half = 1.2 * (count - 1) as f64 / 2.0;
        let radius = half / 30f64.to_radians().sin();
        for p in &all {
            assert_eq!((p.ahead_m, p.turn_deg), (0.0, 0.0));
            let centre = DVec3::new(-radius, 0.0, 0.0);
            let inner = all.iter().map(|q| q.left_m.abs()).fold(f64::INFINITY, f64::min);
            let on_arc = DVec3::new(-(p.delay_s * SPEED) + (radius * radius - inner * inner).sqrt() - radius, p.left_m, 0.0);
            assert!((on_arc.distance(centre) - radius).abs() < 1e-9, "{count} : {p:?}");
        }
        assert!(all.iter().any(|p| p.delay_s == 0.0) && all.iter().all(|p| p.delay_s >= 0.0));
    }
}

#[test]
fn a_real_arc_keeps_the_spacing_and_turns_every_box_outwards() {
    let s = setup(SubModule::Endfire, RowShape::Arc, 5);
    let all = places(&s);
    let front: Vec<_> = all.iter().step_by(3).collect();
    assert!((front[0].turn_deg - 30.0).abs() < 1e-9 && (front[4].turn_deg + 30.0).abs() < 1e-9);
    assert!(front[0].left_m > 0.0 && front[0].ahead_m < 0.0);
    assert_eq!((front[2].ahead_m, front[2].left_m), (0.0, 0.0));
    for pair in front.windows(2) {
        let gap = (pair[0].ahead_m - pair[1].ahead_m).hypot(pair[0].left_m - pair[1].left_m);
        assert!((gap - 1.2).abs() < 0.01, "{gap}");
    }
    // Chaque endfire recule dans son propre axe.
    let (a, b) = (all[0], all[1]);
    assert!(((a.left_m - b.left_m) / (a.ahead_m - b.ahead_m) - 30f64.to_radians().tan()).abs() < 1e-9);
}

#[test]
fn absurd_setups_are_refused_and_collisions_announced() {
    let s = setup(SubModule::Endfire, RowShape::Line, 4);
    for bad in [
        SubSetup { count: 0, ..s }, SubSetup { count: 30, ..s }, SubSetup { depth_count: 1, ..s },
        SubSetup { spacing_m: 0.0, ..s }, SubSetup { spacing_m: f64::NAN, ..s }, SubSetup { angle_deg: 200.0, ..s },
        SubSetup { count: usize::MAX, ..s },
    ] {
        assert!(bad.places(TURNED_M, SPEED).is_err(), "{bad:?}");
    }
    assert!(s.overlap(1.1, 0.8).is_none());
    assert!(s.overlap(1.3, 0.8).is_some());
    assert!(s.overlap(1.1, 1.5).is_some());
    // À l'arrière d'un arc, la place manque plus tôt.
    assert!(SubSetup { shape: RowShape::Arc, ..s }.overlap(1.1, 0.8).is_some());
}
