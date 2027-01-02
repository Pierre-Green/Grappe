//! La réponse qu'on écoute est celle que la prédiction calcule.

mod common;

use glam::DVec3;
use grappe_acoustics::air::Atmosphere;
use grappe_acoustics::scene::{PlacedSystem, Surface, SurfaceRole};
use grappe_acoustics::source::{Pattern, PlacedSource};
use grappe_acoustics::{listen, Channel, Listening, Matrix, Feed, Output, predict, BandSelection, SoundScene};
use std::f64::consts::TAU;

const RATE: u32 = 48_000;

fn cabinet(id: &str, y: f64, gain: f64, delay_s: f64) -> PlacedSystem<'_> {
    let origin = DVec3::new(0.0, y, 1.7);
    let pattern = Pattern::Cone { half_horizontal_deg: 45.0, half_vertical_deg: 30.0 };
    let source = PlacedSource {
        origin, center: origin, forward: DVec3::X, up: DVec3::Z, balloons: common::balloons(pattern), pattern,
        gain, delay_s, band_hz: None,
    };
    PlacedSystem {
        id, name: id, x: 0.0, y, azimuth_deg: 0.0, gain_db: 0.0, matrix: Matrix::default(), enabled: true, has_subs: false,
        sources: vec![source], corners: Vec::new(),
    }
}

fn scene<'a>(surfaces: &'a [Surface], cabinets: Vec<PlacedSystem<'a>>) -> SoundScene<'a> {
    SoundScene {
        name: "essai", atmosphere: Atmosphere::default(), phase: Default::default(), surfaces: surfaces.into(), autofilter: Default::default(), target: None,
        arrays: Vec::new(), cabinets, playing: Vec::new(), problems: Vec::new(), reflections: Default::default(), solids: Vec::new(), waves: None,
    }
}

fn public() -> Surface {
    Surface {
        id: "public".into(), name: "public".into(), role: SurfaceRole::Audience, x: 5.0, y: 0.0, z: 0.0,
        azimuth_deg: 0.0, incline_deg: 0.0, length: 30.0, front_width: 20.0, rear_width: 20.0, ear_height: 1.7,
        enabled: true, max_relative_db: None, target_levels_dba: None,
    }
}

/// Une source en face, le même signal sur L et R : les deux oreilles entendent ceci.
fn mono(heard: &Listening) -> Vec<f32> {
    let [l, r] = &heard.channels[..] else { panic!("deux canaux") };
    let sum = |ear: usize| -> Vec<f32> { l.ears[ear].iter().zip(&r.ears[ear]).map(|(a, b)| a + b).collect() };
    assert_eq!(sum(0), sum(1));
    sum(0)
}

fn peak(h: &[f32]) -> (usize, f32) {
    h.iter().copied().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap()
}

/// Module de la réponse à une fréquence, dB.
fn at(h: &[f32], f: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (n, v) in h.iter().enumerate() {
        let (s, c) = (TAU * f * n as f64 / f64::from(RATE)).sin_cos();
        re += f64::from(*v) * c;
        im -= f64::from(*v) * s;
    }
    10.0 * (re * re + im * im).log10()
}

#[test]
fn each_source_arrives_when_and_as_loud_as_it_should() {
    // À égale distance, la seconde retardée de 10 ms, en polarité inverse et moitié moins forte.
    let scene = scene(&[], vec![cabinet("a", 0.0, 1.0, 0.0), cabinet("b", 0.0, -0.5, 0.010)]);
    let heard = listen(&scene, DVec3::new(10.0, 0.0, 1.7), Output::Speakers, None, RATE).unwrap();
    let lead = (heard.lead_s * f64::from(RATE)).round() as usize;
    let impulse = mono(&heard);
    let (first, a) = peak(&impulse);
    assert!(first.abs_diff(lead) <= 1, "arrive à {first} au lieu de {lead}");
    let (second, b) = peak(&impulse[first + 100..]);
    assert!((second + 100).abs_diff(480) <= 1, "la seconde suit de {} échantillons", second + 100);
    assert!(a > 0.0 && b < 0.0, "la polarité s'entend : {a} et {b}");
    assert!((b / a + 0.5).abs() < 0.03, "{b} pour {a}");
}

#[test]
fn it_is_the_predicted_response_relative_to_the_audience() {
    let surfaces = [public()];
    let scene = scene(&surfaces, vec![cabinet("a", 0.0, 0.3, 0.0)]);
    let reference = predict(&scene, BandSelection::Wide, 2.0, None, None).unwrap().reference_db.unwrap();
    let place = DVec3::new(20.0, 0.0, 9.0);
    let heard = listen(&scene, place, Output::Speakers, None, RATE).unwrap();
    let air = Atmosphere::default();
    let origin = DVec3::new(0.0, 0.0, 1.7);
    for f in [250.0, 1000.0, 4000.0, 10_000.0] {
        let source = scene.cabinets[0].sources[0];
        let r = grappe_acoustics::source::Radiator::new(source, f, air.speed_of_sound(), air.absorption_db_per_m(f));
        let expected = 10.0 * r.pressure(place).norm_sqr().log10() - reference;
        assert!((at(&mono(&heard), f) - expected).abs() < 0.1, "{f} Hz : {:.2} pour {expected:.2}", at(&mono(&heard), f));
    }
    // De près on entend plus fort, et la différence est celle de la carte.
    let near = listen(&scene, origin + DVec3::X * 6.0, Output::Speakers, None, RATE).unwrap();
    assert!(near.relative_db > heard.relative_db + 6.0);
}

#[test]
fn a_silent_scene_and_a_strange_rate_are_refused() {
    assert!(listen(&scene(&[], Vec::new()), DVec3::X, Output::Speakers, None, RATE).unwrap_err().contains("aucune enceinte"));
    let one = scene(&[], vec![cabinet("a", 0.0, 1.0, 0.0)]);
    assert!(listen(&one, DVec3::X, Output::Speakers, None, 100).is_err());
}

fn only(channel: Channel, gain_db: f64) -> Matrix {
    Matrix(vec![Feed { channel, gain_db }])
}

#[test]
fn facing_the_stage_minus_y_is_heard_on_the_left() {
    let mut scene = scene(&[], vec![cabinet("jardin", -7.0, 1.0, 0.0)]);
    scene.cabinets[0].matrix = only(Channel::L, 0.0);
    let heard = listen(&scene, DVec3::new(7.0, 0.0, 1.7), Output::Sphere, None, RATE).unwrap();
    assert!(heard.channels[1].ears.iter().flatten().all(|v| *v == 0.0), "R n'y va pas");
    let [left, right] = &heard.channels[0].ears;
    assert!(at(left, 8000.0) - at(right, 8000.0) > 6.0, "l'ombre de la tête s'entend dans l'aigu");
    assert!((at(left, 60.0) - at(right, 60.0)).abs() < 1.0, "et pas dans le grave");
    // Passé derrière elle, à l'extérieur, on l'entend de l'autre oreille.
    let outside = listen(&scene, DVec3::new(7.0, -14.0, 1.7), Output::Sphere, None, RATE).unwrap();
    let [left_out, right_out] = &outside.channels[0].ears;
    assert!(at(right_out, 8000.0) - at(left_out, 8000.0) > 6.0);
    // À 45°, Woodworth donne (a/c)·(π/4 + sin 45°), soit 0,38 ms.
    let late = (peak(right).0 as f64 - peak(left).0 as f64) / f64::from(RATE) * 1000.0;
    assert!((late - 0.38).abs() < 0.08, "{late} ms");

    // De l'autre côté, tout s'inverse.
    let mut mirrored = self::scene(&[], vec![cabinet("cour", 7.0, 1.0, 0.0)]);
    mirrored.cabinets[0].matrix = only(Channel::R, 0.0);
    let other = listen(&mirrored, DVec3::new(7.0, 0.0, 1.7), Output::Sphere, None, RATE).unwrap();
    let same = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
    assert!(same(left, &other.channels[1].ears[1]) && same(right, &other.channels[1].ears[0]));
}

#[test]
fn each_send_is_worth_its_decibels() {
    let level = |matrix: Matrix, channel: usize| {
        let mut scene = scene(&[], vec![cabinet("a", 0.0, 1.0, 0.0)]);
        scene.cabinets[0].matrix = matrix;
        at(&listen(&scene, DVec3::X * 10.0, Output::Speakers, None, RATE).unwrap().channels[channel].ears[0], 1000.0)
    };
    let full = level(only(Channel::L, 0.0), 0);
    assert!((level(only(Channel::L, -12.0), 0) - full + 12.0).abs() < 1e-3);
    for channel in [0, 1] {
        assert!((level(Matrix::default(), channel) - full + 6.0).abs() < 1e-3, "mono : −6 dB de chaque");
    }
}

#[test]
fn loudspeakers_get_a_direction_but_no_head() {
    // `side` positif : à gauche de l'auditeur, à 10 m devant lui ou derrière.
    let speakers = |side: f64, ahead: f64| {
        let mut source = cabinet("a", -side, 1.0, 0.0);
        (source.sources[0].pattern, source.sources[0].balloons) = (Pattern::Omni, common::balloons(Pattern::Omni));
        source.matrix = only(Channel::L, 0.0);
        listen(&scene(&[], vec![source]), DVec3::new(ahead, 0.0, 1.7), Output::Speakers, None, RATE).unwrap().channels.swap_remove(0).ears
    };
    let front = speakers(0.0, 10.0);
    assert_eq!(front[0], front[1]);
    // Un peu à gauche : plus fort de ce côté, et rien d'autre ne change, ni l'instant ni le timbre.
    let [left, right] = speakers(3.0, 10.0);
    assert_eq!(peak(&left).0, peak(&right).0);
    let lean = [100.0, 1000.0, 8000.0].map(|f| at(&left, f) - at(&right, f));
    assert!(lean[0] > 3.0 && lean.iter().all(|l| (l - lean[0]).abs() < 0.01), "{lean:?}");
    let power = |ears: &[Vec<f32>; 2]| ears.iter().map(|e| 10f64.powf(at(e, 1000.0) / 10.0)).sum::<f64>();
    // Sans public, chaque place est sa propre référence : la puissance reste donc la même.
    assert!((10.0 * (power(&[left.clone(), right.clone()]) / power(&front)).log10()).abs() < 0.2);
    // Au-delà de 30°, tout sort du haut-parleur de ce côté.
    let [_, far] = speakers(20.0, 10.0);
    assert!(peak(&far).1.abs() < 1e-6);
    // Derrière se replie devant, et la droite est le miroir de la gauche.
    let same = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
    let behind = speakers(3.0, -10.0);
    let mirrored = speakers(-3.0, 10.0);
    assert!(same(&left, &behind[0]) && same(&right, &behind[1]));
    assert!(same(&left, &mirrored[1]) && same(&right, &mirrored[0]));
}
