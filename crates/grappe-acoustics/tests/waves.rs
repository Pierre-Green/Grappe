//! Le calcul d'ondes, branché à la prédiction : là où rien n'arrête le son, il rend le même
//! niveau que les réflexions ; derrière un mur, beaucoup moins.

mod common;

use glam::{DAffine3, DVec3};
use grappe_acoustics::air::Atmosphere;
use grappe_acoustics::material::{Basis, Material, MaterialFamily, Matter, Nature};
use grappe_acoustics::scene::{Phase, PlacedSystem, Surface, SurfaceRole};
use grappe_acoustics::source::{Pattern, PlacedSource};
use grappe_acoustics::waves::{compute, Engine, Solid};
use grappe_acoustics::{predict, BandSelection, Reflections, SoundScene};
use std::sync::Arc;

fn grass() -> Material {
    let matter = Matter { density_kg_m3: 1200.0, thickness_mm: 100.0, nature: Nature::Porous { flow_resistivity: 200_000.0 } };
    Material { family: MaterialFamily::Ground, matter: Some(matter), ..concrete() }
}

fn concrete() -> Material {
    Material {
        id: "m".into(), name: "Essai".into(), family: MaterialFamily::Masonry, matter: None,
        absorption: [0.01; 6], scattering: [0.0; 6], basis: Basis::Estimated, note: String::new(),
    }
}

/// Deux subs au sol, le second en retard et inversé, et une petite surface à 20 m.
fn scene(ground: &Material) -> SoundScene<'_> {
    let sub = |id, y: f64, gain, delay_s| {
        let at = DVec3::new(0.0, y, 0.5);
        let source = PlacedSource {
            origin: at, center: at, forward: DVec3::X, up: DVec3::Z, balloons: common::balloons(Pattern::Omni), pattern: Pattern::Omni, gain, delay_s, band_hz: None,
        };
        PlacedSystem {
            id, name: id, x: 0.0, y, azimuth_deg: 0.0, gain_db: 0.0, matrix: Default::default(), enabled: true, has_subs: true, sources: vec![source], corners: Vec::new(),
        }
    };
    let floor = Surface {
        id: "p".into(), name: "p".into(), role: SurfaceRole::Audience, x: 14.0, y: 0.0, z: 0.0, azimuth_deg: 0.0, incline_deg: 0.0,
        length: 6.0, front_width: 8.0, rear_width: 8.0, ear_height: 1.7, enabled: true, max_relative_db: None, target_levels_dba: None,
    };
    SoundScene {
        name: "essai", atmosphere: Atmosphere::default(), phase: Phase::Real, surfaces: vec![floor].into(), autofilter: Default::default(), target: None,
        reflections: Reflections::new(Some(ground), vec![]), solids: Vec::new(), waves: None, arrays: Vec::new(),
        cabinets: vec![sub("a", 2.0, 1.0, 0.0), sub("b", -1.0, -0.6, 0.004)], playing: Vec::new(), problems: Vec::new(),
    }
}

fn levels(s: &SoundScene, frequency_hz: f64) -> Vec<f64> {
    predict(s, BandSelection::ThirdOctave { frequency_hz }, 1.0, None, None).unwrap().surfaces.remove(0).levels_db
}

#[test]
fn over_grass_both_calculations_agree() {
    let grass = grass();
    let mut s = scene(&grass);
    let bands = [31.5, 50.0, 80.0, 125.0, 160.0];
    let before = bands.map(|f| levels(&s, f));
    let high = levels(&s, 1000.0);
    s.waves = Some(Arc::new(compute(&s, &[], None, None, Engine::Cpu, &|| true).unwrap()));
    for (f, before) in bands.iter().zip(before) {
        let worst = levels(&s, *f).iter().zip(before).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        assert!(worst < 0.6, "{f} Hz : {worst:.2} dB");
    }
    // Au-dessus, rien ne change.
    assert_eq!(levels(&s, 1000.0), high);
    // En phase idéale, le calcul d'ondes ne vaut pas.
    s.phase = Phase::Ideal;
    let used = |s: &SoundScene| predict(s, BandSelection::Wide, 1.0, None, None).unwrap().assumptions.iter().any(|a| a.contains("calcul d'ondes"));
    assert!(!used(&s));
    s.phase = Phase::Real;
    assert!(used(&s));
}

#[test]
fn a_solid_wall_hides_the_subs() {
    let concrete = concrete();
    let points: Vec<DVec3> = (0..8).map(|i| DVec3::new([8.0, 8.5][i & 1], [-12.0, 12.0][i >> 1 & 1], [0.0, 7.0][i >> 2])).collect();
    let triangles: Vec<[usize; 3]> = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]].iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]).collect();
    let mut s = scene(&concrete);
    let open = levels(&s, 125.0);
    s.solids = vec![Solid { points: &points, triangles: &triangles, to_room: DAffine3::IDENTITY, material: &concrete, wall_mm: None }];
    s.waves = Some(Arc::new(compute(&s, &[], None, None, Engine::Cpu, &|| true).unwrap()));
    let mean = |l: &[f64]| l.iter().sum::<f64>() / l.len() as f64;
    let lost = mean(&open) - mean(&levels(&s, 125.0));
    assert!((8.0..25.0).contains(&lost), "{lost}");
}
