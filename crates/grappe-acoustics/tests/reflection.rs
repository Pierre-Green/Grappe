//! Les premières réflexions, contre des calculs faits autrement.

mod common;

use glam::DVec3;
use grappe_acoustics::air::Atmosphere;
use grappe_acoustics::material::{Basis, Material, MaterialFamily, Matter, Nature};
use grappe_acoustics::reflection::{faddeeva, Face, Open, Reflector};
use grappe_acoustics::scene::{Phase, PlacedSystem, Surface, SurfaceRole};
use grappe_acoustics::source::{Pattern, PlacedSource};
use grappe_acoustics::{listen, predict, BandSelection, Output, Reflections, SoundScene};
use num_complex::Complex64;
use std::f64::consts::TAU;

const CONE: Pattern = Pattern::Cone { half_horizontal_deg: 45.0, half_vertical_deg: 30.0 };

fn material(absorption: f64, scattering: f64) -> Material {
    Material {
        id: "m".into(), name: "Essai".into(), family: MaterialFamily::Masonry, matter: None,
        absorption: [absorption; 6], scattering: [scattering; 6], basis: Basis::Estimated, note: String::new(),
    }
}

fn grass() -> Material {
    let matter = Matter { density_kg_m3: 1200.0, thickness_mm: 100.0, nature: Nature::Porous { flow_resistivity: 200_000.0 } };
    Material { family: MaterialFamily::Ground, matter: Some(matter), ..material(0.5, 0.0) }
}

fn placed<'a>(id: &'a str, at: DVec3, pattern: Pattern) -> PlacedSystem<'a> {
    let source = PlacedSource {
        origin: at, center: at, forward: DVec3::X, up: DVec3::Z, balloons: common::balloons(pattern), pattern, gain: 1.0, delay_s: 0.0, band_hz: None,
    };
    PlacedSystem {
        id, name: id, x: at.x, y: at.y, azimuth_deg: 0.0, gain_db: 0.0, matrix: Default::default(), enabled: true,
        has_subs: pattern == Pattern::Omni, sources: vec![source], corners: Vec::new(),
    }
}

fn scene<'a>(cabinets: Vec<PlacedSystem<'a>>, reflections: Reflections<'a>, phase: Phase) -> SoundScene<'a> {
    SoundScene {
        name: "essai", atmosphere: Atmosphere::default(), phase, surfaces: Vec::new().into(), autofilter: Default::default(), target: None,
        reflections, solids: Vec::new(), waves: None, arrays: Vec::new(), cabinets, playing: Vec::new(), problems: Vec::new(),
    }
}

/// Énergie en un point : le premier d'une petite surface posée là.
fn energy(mut s: SoundScene, at: DVec3, frequency_hz: f64) -> f64 {
    let spot = Surface {
        id: "ici".into(), name: "ici".into(), role: SurfaceRole::Audience, x: at.x, y: at.y + 0.05, z: at.z, azimuth_deg: 0.0, incline_deg: 0.0,
        length: 0.1, front_width: 0.1, rear_width: 0.1, ear_height: 0.0, enabled: true, max_relative_db: None, target_levels_dba: None,
    };
    s.surfaces = vec![spot].into();
    let maps = predict(&s, BandSelection::ThirdOctave { frequency_hz }, 0.1, None, None).unwrap();
    assert!((DVec3::from_slice(&maps.surfaces[0].points) - at).length() < 1e-9);
    10f64.powf(maps.surfaces[0].levels_db[0] / 10.0)
}

fn free(at: DVec3, point: DVec3, pattern: Pattern, f: f64) -> f64 {
    energy(scene(vec![placed("a", at, pattern)], Reflections::default(), Phase::Real), point, f)
}

fn close(found: f64, known: f64) {
    assert!((10.0 * (found / known).log10()).abs() < 0.01, "{found} au lieu de {known}");
}

/// Un pavé, ses triangles tournés vers l'extérieur ou en vrac.
fn block(low: DVec3, high: DVec3) -> Vec<Face> {
    let points: Vec<DVec3> = (0..8).map(|i| DVec3::new([low.x, high.x][i & 1], [low.y, high.y][i >> 1 & 1], [low.z, high.z][i >> 2])).collect();
    let quads = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
    let triangles: Vec<_> = quads.iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]).collect();
    Face::of(&points, &triangles).0
}

fn made_of(faces: Vec<Face>, material: &Material) -> Vec<Reflector<'_>> {
    faces.into_iter().map(|f| Reflector { face: Some(f), material }).collect()
}

#[test]
fn the_error_function_matches_known_values() {
    let known = [
        ((0.0, 0.0), (1.0, 0.0)),
        ((0.0, 1.0), (0.427_583_576_155_807, 0.0)),
        ((1.0, 1.0), (0.304_744_205_256_912_6, 0.208_218_938_202_831_6)),
        ((2.0, 0.0), (0.018_315_638_888_734_18, 0.340_026_217_066_066_3)),
    ];
    for ((x, y), (re, im)) in known {
        let found = faddeeva(Complex64::new(x, y));
        assert!((found - Complex64::new(re, im)).norm() < 1e-10, "{x} + {y}j : {found}");
    }
}

/// Une enceinte directive, un sol qui en garde une part : au-dessus de 320 Hz, les énergies
/// s'ajoutent, et la réflexion est ce que l'enceinte envoie vers l'auditeur vu sous le sol.
#[test]
fn a_floor_adds_what_the_speaker_sends_towards_it() {
    let (at, ear) = (DVec3::new(0.0, 0.0, 6.0), DVec3::new(15.0, 2.0, 1.7));
    let floor = material(0.2, 0.1);
    for f in [500.0, 2000.0] {
        let found = energy(scene(vec![placed("a", at, CONE)], Reflections::new(Some(&floor), vec![]), Phase::Real), ear, f);
        close(found, free(at, ear, CONE, f) + 0.72 * free(at, ear * DVec3::new(1.0, 1.0, -1.0), CONE, f));
    }
}

/// Dans le grave, le sol dur s'ajoute avec sa phase : comme un second sub, enterré.
#[test]
fn in_the_low_end_a_hard_floor_is_a_buried_twin() {
    let (at, ear) = (DVec3::new(0.0, 0.0, 5.0), DVec3::new(12.0, 0.0, 3.0));
    let hard = material(0.0, 0.0);
    for f in [40.0, 63.0, 100.0] {
        let twin = vec![placed("a", at, Pattern::Omni), placed("b", at * DVec3::new(1.0, 1.0, -1.0), Pattern::Omni)];
        let known = energy(scene(twin, Reflections::default(), Phase::Real), ear, f);
        let alone = || vec![placed("a", at, Pattern::Omni)];
        for phase in [Phase::Real, Phase::Sides, Phase::Ideal] {
            close(energy(scene(alone(), Reflections::new(Some(&hard), vec![]), phase), ear, f), known);
        }
    }
}

/// La solution exacte au-dessus d'un sol qui réagit localement : une source image, et une
/// ligne de sources à une profondeur complexe (Di et Gilbert, 1993), intégrée ici.
#[test]
fn a_soft_ground_matches_the_exact_solution() {
    let c = 343.2;
    for (f, across, height) in [(50.0, 20.0, 2.2), (100.0, 30.0, 2.2), (250.0, 30.0, 9.7), (1000.0, 15.0, 3.0)] {
        let k = TAU * f / c;
        let admittance = grass().matter.unwrap().impedance(f).inv();
        let wave = |depth: Complex64| {
            let r = (across * across + depth * depth).sqrt();
            (-Complex64::i() * k * r).exp() / r
        };
        let step = 0.002;
        let line: Complex64 = (0..(40.0 / (k * admittance.re * step)) as usize)
            .map(|i| {
                let q = (i as f64 + 0.5) * step;
                (-k * admittance * q).exp() * wave(Complex64::new(height, -q)) * step
            })
            .sum();
        let image = wave(height.into());
        let known = (image - 2.0 * k * admittance * line) / image;
        let length = across.hypot(height);
        let found = grass().reaction(f).reflected(height / length, k * length);
        assert!((found - known).norm() < 0.05, "{f} Hz : {found} au lieu de {known}");
    }
}

#[test]
fn a_block_has_six_faces_open_to_the_outside() {
    let faces = block(DVec3::new(10.0, -5.0, 0.0), DVec3::new(10.5, 5.0, 4.0));
    let areas: Vec<f64> = faces.iter().map(|f| f.area_m2).collect();
    let known = [40.0, 40.0, 5.0, 5.0, 2.0, 2.0];
    assert!(areas.len() == 6 && areas.iter().zip(known).all(|(a, k)| (a - k).abs() < 1e-9), "{areas:?}");
    assert!(faces.iter().all(|f| f.open != Open::Both));
}

/// Seule la face tournée vers l'enceinte renvoie, et seulement là où l'angle tombe dessus.
#[test]
fn a_wall_reflects_from_its_near_side_only() {
    let concrete = material(0.19, 0.0);
    let wall = || Reflections::new(None, made_of(block(DVec3::new(20.0, -5.0, 0.0), DVec3::new(20.5, 5.0, 8.0)), &concrete));
    let at = DVec3::new(0.0, 0.0, 3.0);
    let with = |ear| energy(scene(vec![placed("a", at, CONE)], wall(), Phase::Real), ear, 1000.0);
    let ear = DVec3::new(12.0, 1.0, 2.0);
    close(with(ear), free(at, ear, CONE, 1000.0) + 0.81 * free(at, DVec3::new(28.0, 1.0, 2.0), CONE, 1000.0));
    // Derrière le mur, puis trop à côté.
    for ear in [DVec3::new(25.0, 1.0, 2.0), DVec3::new(12.0, 15.0, 2.0)] {
        close(with(ear), free(at, ear, CONE, 1000.0));
    }
}

/// Une face trop petite pour l'onde en renvoie moins : c'est la loi de Rindel, recopiée ici.
#[test]
fn a_small_panel_lets_long_waves_go_round() {
    let hard = material(0.0, 0.0);
    let (at, ear) = (DVec3::new(0.0, 0.0, 3.0), DVec3::new(10.0, 0.0, 3.0));
    let panel = made_of(block(DVec3::new(20.0, -1.0, 2.0), DVec3::new(20.1, 1.0, 4.0)), &hard);
    let found = energy(scene(vec![placed("a", at, CONE)], Reflections::new(None, panel), Phase::Real), ear, 400.0);
    let speed = Atmosphere::default().speed_of_sound();
    let limit = speed * (2.0 * 20.0 * 10.0 / 30.0) / (2.0 * 4.0);
    assert!(limit > 500.0);
    let back = (found - free(at, ear, CONE, 400.0)) / free(at, DVec3::new(30.0, 0.0, 3.0), CONE, 400.0);
    assert!((back / (400.0 / limit).powi(2) - 1.0).abs() < 0.03, "{back}");
}

/// Une boîte posée devant le point de rebond coupe la réflexion du sol, pas le son direct.
#[test]
fn an_object_in_the_way_stops_the_floor_reflection() {
    let (dull, hard) = (material(1.0, 0.0), material(0.0, 0.0));
    let (at, ear) = (DVec3::new(0.0, 0.0, 6.0), DVec3::new(20.0, 0.0, 6.0));
    let low = made_of(block(DVec3::new(8.0, -3.0, 0.0), DVec3::new(12.0, 3.0, 2.0)), &dull);
    let found = energy(scene(vec![placed("a", at, CONE)], Reflections::new(Some(&hard), low), Phase::Real), ear, 1000.0);
    close(found, free(at, ear, CONE, 1000.0));
}

/// Un angle droit entre un mur et le sol : deux réflexions simples et une double.
#[test]
fn a_corner_sends_the_sound_back_three_ways() {
    let hard = material(0.0, 0.0);
    let (at, ear) = (DVec3::new(0.0, 0.0, 3.0), DVec3::new(8.0, 0.0, 2.0));
    let wall = made_of(block(DVec3::new(20.0, -40.0, 0.0), DVec3::new(21.0, 40.0, 30.0)), &hard);
    let found = energy(scene(vec![placed("a", at, CONE)], Reflections::new(Some(&hard), wall), Phase::Real), ear, 2000.0);
    let images = [ear, DVec3::new(8.0, 0.0, -2.0), DVec3::new(32.0, 0.0, 2.0), DVec3::new(32.0, 0.0, -2.0)];
    close(found, images.iter().map(|p| free(at, *p, CONE, 2000.0)).sum());
}

/// À l'intérieur d'une enveloppe, les murs répondent ; d'une masse pleine, rien.
#[test]
fn only_a_hollow_object_reflects_inside() {
    let hard = material(0.0, 0.0);
    let (at, ear) = (DVec3::new(0.0, 0.0, 3.0), DVec3::new(6.0, 1.0, 2.0));
    let inside = |hollow: bool| {
        let mut faces = block(DVec3::new(-10.0, -8.0, 0.0), DVec3::new(15.0, 8.0, 7.0));
        if hollow {
            faces.iter_mut().for_each(|f| f.open = Open::Both);
        }
        energy(scene(vec![placed("a", at, CONE)], Reflections::new(None, made_of(faces, &hard)), Phase::Real), ear, 1000.0)
    };
    let direct = free(at, ear, CONE, 1000.0);
    close(inside(false), direct);
    let images = [DVec3::new(-26.0, 1.0, 2.0), DVec3::new(24.0, 1.0, 2.0), DVec3::new(6.0, -17.0, 2.0), DVec3::new(6.0, 15.0, 2.0), DVec3::new(6.0, 1.0, -2.0), DVec3::new(6.0, 1.0, 12.0)];
    close(inside(true), direct + images.iter().map(|p| free(at, *p, CONE, 1000.0)).sum::<f64>());
}

/// À l'écoute, le sol arrive après le direct : 2,47 ms pour une enceinte à 8 m, à 30 m.
#[test]
fn the_floor_is_heard_after_the_speaker() {
    let hard = material(0.0, 0.0);
    let (at, ear) = (DVec3::new(0.0, 0.0, 8.0), DVec3::new(30.0, 0.0, 1.65));
    let heard = |ground| {
        let s = scene(vec![placed("a", at, CONE)], Reflections::new(ground, vec![]), Phase::Real);
        listen(&s, ear, Output::Speakers, None, 48_000).unwrap()
    };
    let (dry, wet) = (heard(None), heard(Some(&hard)));
    let scale = 10f32.powf(wet.relative_db as f32 / 20.0) / 10f32.powf(dry.relative_db as f32 / 20.0);
    assert_eq!(scale, 1.0);
    let peak = |h: &[f32]| h.iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).map(|(i, v)| (i, *v)).unwrap();
    let (direct, _) = peak(&dry.channels[0].ears[0]);
    let after: Vec<f32> = wet.channels[0].ears[0].iter().enumerate().map(|(i, v)| if i < direct + 48 { 0.0 } else { *v }).collect();
    let speed = Atmosphere::default().speed_of_sound();
    let known = (30f64.hypot(9.65) - 30f64.hypot(6.35)) / speed * 48_000.0;
    let late = peak(&after).0 as f64 - direct as f64;
    assert!((late - known).abs() <= 1.0, "{late} échantillons au lieu de {known}");
}
