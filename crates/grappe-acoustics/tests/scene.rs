//! La prédiction et ses réglages sur une scène construite à la main : aucune grappe
//! calculée, aucun projet.

mod common;

use glam::DVec3;
use grappe_acoustics::air::Atmosphere;
use grappe_acoustics::fir::Fir;
use grappe_acoustics::scene::{AimedTarget, PlacedSystem, SceneTarget, Surface, SurfaceRole};
use grappe_acoustics::source::{Mouth, Pattern, PlacedSource};
use grappe_acoustics::{autofilter, gains, point_response, predict, BandSelection, GainStatus, SoundScene, TargetGroup};

fn techno() -> TargetGroup {
    serde_json::from_str(include_str!("../../../src-tauri/assets/targets/techno.json")).unwrap()
}

fn public() -> Surface {
    Surface {
        id: "public".into(), name: "public".into(), role: SurfaceRole::Audience, x: 8.0, y: 0.0, z: 0.0,
        azimuth_deg: 0.0, incline_deg: 0.0, length: 60.0, front_width: 20.0, rear_width: 20.0, ear_height: 1.7,
        enabled: true, max_relative_db: None, target_levels_dba: None,
    }
}

/// Une colonne de guides plans, chaque boîte inclinée d'un degré de plus que celle du dessus.
fn column<'a>(id: &'a str, x: f64, boxes: usize, gain_db: f64) -> PlacedSystem<'a> {
    let mouth = Mouth { height_m: 0.48, radius_m: None, half_coverage_deg: 45.0, omni_below_hz: Some(400.0) };
    let source = |i: usize| {
        let (s, c) = (i as f64).to_radians().sin_cos();
        let origin = DVec3::new(x, 0.0, 9.0 - 0.55 * i as f64);
        PlacedSource {
            origin,
            center: origin,
            balloons: common::balloons(Pattern::Guide(mouth)),
            forward: DVec3::new(c, 0.0, -s),
            up: DVec3::new(s, 0.0, c),
            pattern: Pattern::Guide(mouth),
            gain: 10f64.powf(gain_db / 20.0),
            delay_s: 0.0,
            band_hz: None,
        }
    };
    PlacedSystem {
        id, name: id, x, y: 0.0, azimuth_deg: 0.0, gain_db, matrix: Default::default(), enabled: true, has_subs: false,
        sources: (0..boxes).map(source).collect(), corners: Vec::new(),
    }
}

fn scene<'a>(surfaces: &'a [Surface], group: &'a TargetGroup, level_dba: f64) -> SoundScene<'a> {
    let settings = SceneTarget { group_id: "techno".into(), level_dba, reference_m: 20.0, drop_per_doubling_db: 6.0 };
    SoundScene {
        name: "essai", atmosphere: Atmosphere::default(), phase: Default::default(), surfaces: surfaces.into(), autofilter: Default::default(),
        target: Some(AimedTarget { settings, group: Some(group) }), arrays: vec![column("face", 0.0, 8, 0.0)],
        cabinets: Vec::new(), playing: Vec::new(), problems: Vec::new(), reflections: Default::default(), solids: Vec::new(), waves: None,
    }
}

fn db(g: f64) -> f64 {
    20.0 * g.abs().log10()
}

#[test]
fn a_flat_fir_is_a_pure_delay() {
    for (rate, taps, used) in [(48_000.0, 256, 255), (96_000.0, 512, 511), (48_000.0, 301, 301), (44_100.0, 8192, 8191)] {
        let h = Fir::design(&[1000.0], &[0.0], rate, taps);
        assert_eq!(h.taps.len(), used);
        for (i, t) in h.taps.iter().enumerate() {
            let expected = if i == h.delay_samples() { 1.0 } else { 0.0 };
            assert!((t - expected).abs() < 1e-9, "point {i} : {t}");
        }
    }
}

#[test]
fn a_fir_is_symmetric_follows_its_curve_and_ignores_the_rate() {
    let bands = [600.0, 1200.0, 2000.0, 4000.0, 8000.0, 16_000.0];
    let gains = [0.0, -4.0, -6.0, -6.0, -3.0, -6.0];
    let a = Fir::design(&bands, &gains, 48_000.0, 256);
    let b = Fir::design(&bands, &gains, 96_000.0, 512);
    assert!(a.taps.iter().zip(a.taps.iter().rev()).all(|(x, y)| x == y), "phase linéaire");
    for (f, g) in bands.iter().zip(gains).skip(2) {
        assert!((db(a.gain_at(*f)) - g).abs() < 0.5, "{f} Hz : {:.2} pour {g}", db(a.gain_at(*f)));
        assert!((db(a.gain_at(*f)) - db(b.gain_at(*f))).abs() < 0.2, "{f} Hz selon fs");
    }
}

/// Somme pondérée A et moyenne des subs d'une cible.
fn heard(g: &TargetGroup, level: f64) -> (f64, f64) {
    let subs = [40.0, 50.0, 63.0, 80.0].map(|f| g.band_level_db(level, f)).iter().sum::<f64>() / 4.0;
    // Pondération A nominale (CEI 61672-1, tableau 3) par tiers d'octave.
    let a = [
        (25.0, -44.7), (31.5, -39.4), (40.0, -34.6), (50.0, -30.2), (63.0, -26.2), (80.0, -22.5),
        (100.0, -19.1), (125.0, -16.1), (160.0, -13.4), (200.0, -10.9), (250.0, -8.6),
        (315.0, -6.6), (400.0, -4.8), (500.0, -3.2), (630.0, -1.9), (800.0, -0.8), (1000.0, 0.0),
        (1250.0, 0.6), (1600.0, 1.0), (2000.0, 1.2), (2500.0, 1.3), (3150.0, 1.2), (4000.0, 1.0),
        (5000.0, 0.5), (6300.0, -0.1), (8000.0, -1.1), (10_000.0, -2.5), (12_500.0, -4.3),
        (16_000.0, -6.6),
    ];
    let e: f64 = a.iter().map(|(f, w)| 10f64.powf((g.band_level_db(level, *f) + w) / 10.0)).sum();
    (10.0 * e.log10(), subs)
}

#[test]
fn a_target_really_has_the_loudness_it_announces() {
    let group = techno();
    for level in [85.0, 95.0, 101.3, 105.0, 112.0] {
        assert!((heard(&group, level).0 - level).abs() < 0.1, "{level}");
    }
}

#[test]
fn the_target_follows_the_subs_with_distance() {
    let surfaces = [public()];
    let g = &techno();
    let s = scene(&surfaces, g, 102.0);
    let aimed = |x: f64| {
        let p = DVec3::new(x, 0.0, 1.7);
        point_response(&s, p, Some("public"), None).unwrap().target_level_dba.unwrap()
    };
    let (near, reference, far) = (aimed(10.0), aimed(20.0), aimed(40.0));
    println!("10 m {near:.1}, 20 m {reference:.1}, 40 m {far:.1} dB(A)");
    assert!((reference - 102.0).abs() < 0.1);
    assert!(near > reference && reference > far);
    // C'est le niveau des subs qui perd 6 dB, pas forcément le dB(A).
    assert!((heard(g, near).1 - heard(g, reference).1 - 6.0).abs() < 0.2);
    assert!((heard(g, reference).1 - heard(g, far).1 - 6.0).abs() < 0.2);
}

#[test]
fn a_single_curve_simply_slides_down() {
    let mut g = techno();
    g.curves.truncate(1);
    for f in [50.0, 1000.0, 10_000.0] {
        assert!((g.band_level_db(100.0, f) - g.band_level_db(90.0, f) - 10.0).abs() < 1e-9);
    }
}

#[test]
fn a_hand_made_scene_goes_from_the_map_to_the_exported_filters() {
    let (surfaces, group) = ([public()], techno());
    let mut s = scene(&surfaces, &group, 100.0);
    s.arrays.push(column("rappel", 40.0, 4, 6.0));
    let band = BandSelection::ThirdOctave { frequency_hz: 4000.0 };
    let map = predict(&s, band, 1.0, Some("face"), None).unwrap();
    let raw = map.surfaces[0].stats.clone().unwrap();
    assert!(raw.std_db > 0.0 && map.slice.is_some());

    // Le rappel est réglé sur la face, qui garde son gain.
    let proposals = gains::propose(&s).unwrap();
    assert_eq!(proposals.iter().map(|p| p.status).collect::<Vec<_>>(), [GainStatus::Reference, GainStatus::Proposed]);

    let result = autofilter::compute(&s).unwrap();
    let files = autofilter::export(&s, &result.filters).unwrap();
    // Un FIR par boîte, et la notice.
    assert_eq!(files.len(), 12 + 1);

    // Éteintes ou non posées, les grappes se taisent.
    s.arrays[0].enabled = false;
    s.arrays[1].sources.clear();
    assert!(predict(&s, band, 1.0, None, None).unwrap().surfaces[0].levels_db.is_empty());
    assert!(autofilter::compute(&s).is_err());
}

#[test]
fn a_lost_target_is_reported_but_the_map_stays() {
    let (surfaces, group) = ([public()], techno());
    let mut s = scene(&surfaces, &group, 100.0);
    s.target.as_mut().unwrap().group = None;
    assert!(autofilter::compute(&s).unwrap_err().contains("introuvable"));
    assert!(predict(&s, BandSelection::Wide, 2.0, None, None).is_ok());
}
