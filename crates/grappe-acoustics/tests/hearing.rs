//! Ce que les oreilles reçoivent, comparé à la physique et à la littérature.

mod common;

use glam::DVec3;
use grappe_acoustics::air::Atmosphere;
use grappe_acoustics::hearing::{arrivals, interaural, Interaural};
use grappe_acoustics::scene::{Phase, PlacedSystem};
use grappe_acoustics::source::{Pattern, PlacedSource};
use grappe_acoustics::{listen, Channel, Feed, Matrix, Output, SoundScene};

const RATE: u32 = 48_000;
const HERE: DVec3 = DVec3::new(20.0, 0.0, 1.7);

/// Une source qui rayonne pareil partout, à `r` m de l'auditeur. Azimut positif à sa gauche.
fn cabinet(id: &str, azimuth_deg: f64, elevation_deg: f64, r: f64, delay_s: f64) -> PlacedSystem<'_> {
    let ((sa, ca), (se, ce)) = (azimuth_deg.to_radians().sin_cos(), elevation_deg.to_radians().sin_cos());
    let origin = HERE + DVec3::new(-ca * ce, -sa * ce, se) * r;
    let source = PlacedSource {
        origin, center: origin, balloons: common::balloons(Pattern::Omni), forward: DVec3::X, up: DVec3::Z,
        pattern: Pattern::Omni, gain: 1.0, delay_s, band_hz: None,
    };
    PlacedSystem {
        id, name: id, x: 0.0, y: 0.0, azimuth_deg: 0.0, gain_db: 0.0, enabled: true, has_subs: false,
        matrix: Matrix(vec![Feed { channel: Channel::L, gain_db: 0.0 }]), sources: vec![source], corners: Vec::new(),
    }
}

fn scene(cabinets: Vec<PlacedSystem<'_>>) -> SoundScene<'_> {
    SoundScene {
        name: "essai", atmosphere: Atmosphere::default(), phase: Default::default(), surfaces: Default::default(), autofilter: Default::default(), target: None,
        arrays: Vec::new(), cabinets, playing: Vec::new(), problems: Vec::new(), reflections: Default::default(), solids: Vec::new(), waves: None,
    }
}

fn ears(output: Output, cabinets: Vec<PlacedSystem>) -> [Vec<f32>; 2] {
    listen(&scene(cabinets), HERE, output, None, RATE).unwrap().channels.swap_remove(0).ears
}

fn one(output: Output, azimuth_deg: f64, elevation_deg: f64) -> [Vec<f32>; 2] {
    ears(output, vec![cabinet("a", azimuth_deg, elevation_deg, 10.0, 0.0)])
}

fn from(output: Output, azimuth_deg: f64, band_hz: f64) -> Interaural {
    interaural(&one(output, azimuth_deg, 0.0), RATE, band_hz).unwrap()
}

/// Niveau d'une oreille dans une octave, dB.
fn level(ear: &[f32], band_hz: f64) -> f64 {
    let mut click = vec![0.0; ear.len()];
    click[0] = 1.0;
    interaural(&[ear.to_vec(), click], RATE, band_hz).unwrap().ild_db
}

#[test]
fn arrivals_come_in_order_with_their_direction() {
    let scene = scene(vec![
        cabinet("derrière", 180.0, 0.0, 20.0, 0.0),
        cabinet("gauche", 90.0, 0.0, 10.0, 0.010),
        cabinet("haut", -30.0, 40.0, 10.0, 0.0),
    ]);
    let all = arrivals(&scene, HERE, None).unwrap();
    assert_eq!(all.iter().map(|a| a.id).collect::<Vec<_>>(), ["haut", "gauche", "derrière"]);
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} pour {b}");
    near(all[0].azimuth_deg, -30.0);
    near(all[0].elevation_deg, 40.0);
    near(all[1].azimuth_deg, 90.0);
    near(all[1].delay_s, 0.010);
    near(all[2].azimuth_deg.abs(), 180.0);
    near(all[2].delay_s, 10.0 / scene.atmosphere.speed_of_sound());
    // Deux fois plus loin : 6 dB de moins, et un peu d'air.
    let drop = all[0].level_db - all[2].level_db;
    assert!((6.0..7.0).contains(&drop), "{drop} dB");
}

/// Référence : la diffraction exacte par une sphère rigide de 8,75 cm (série de Rayleigh),
/// calculée à part. Celle de Brown et Duda n'en est qu'une approche, à 15 % près.
/// Azimut, bande, retard en µs.
const EXACT_ITD_US: [(f64, f64, f64); 9] = [
    (30.0, 125.0, 387.0), (30.0, 500.0, 399.0), (30.0, 2000.0, 289.0),
    (60.0, 125.0, 669.0), (60.0, 500.0, 668.0), (60.0, 2000.0, 563.0),
    (90.0, 125.0, 771.0), (90.0, 500.0, 759.0), (90.0, 2000.0, 682.0),
];

#[test]
fn the_head_stays_close_to_an_exact_sphere() {
    for (azimuth, band, itd) in EXACT_ITD_US {
        let found = from(Output::Sphere, azimuth, band).itd_s * 1e6;
        assert!((found / itd - 1.0).abs() < 0.15, "{azimuth}°, {band} Hz : {found:.0} µs pour {itd}");
    }
}

#[test]
fn left_and_right_mirror_each_other() {
    for output in [Output::Headphones, Output::Sphere] {
        for band in [250.0, 1000.0, 4000.0] {
            let [left, right] = [from(output, 50.0, band), from(output, -50.0, band)];
            assert!(left.itd_s > 0.0 && left.ild_db > 0.0, "la gauche entend en premier et plus fort");
            assert!((left.itd_s + right.itd_s).abs() < 1e-6 && (left.ild_db + right.ild_db).abs() < 1e-3);
        }
        let [left, right] = one(output, 0.0, 0.0);
        assert_eq!(left, right, "une source au milieu reste au milieu");
    }
}

/// Mesure brute du mannequin dans SADIE II, à 0° d'élévation : azimut, bande, retard en µs.
/// Il a la tête plus grosse que notre sphère.
const KU100_ITD_US: [(f64, f64, f64); 9] = [
    (30.0, 250.0, 453.0), (30.0, 500.0, 443.0), (30.0, 1000.0, 286.0),
    (60.0, 250.0, 766.0), (60.0, 500.0, 755.0), (60.0, 1000.0, 693.0),
    (90.0, 250.0, 891.0), (90.0, 500.0, 844.0), (90.0, 1000.0, 786.0),
];

#[test]
fn the_measured_head_keeps_its_delays() {
    for (azimuth, band, itd) in KU100_ITD_US {
        let found = from(Output::Headphones, azimuth, band).itd_s * 1e6;
        assert!((found - itd).abs() < 60.0, "{azimuth}°, {band} Hz : {found:.0} µs pour {itd}");
    }
    // En montant, une source sur le côté se rapproche des deux oreilles à la fois.
    let itd = [0.0, 30.0, 60.0, 90.0].map(|up| interaural(&one(Output::Headphones, 90.0, up), RATE, 500.0).unwrap().itd_s);
    assert!(itd.windows(2).all(|w| w[1] < w[0] - 50e-6), "{itd:?}");
    assert!(itd[3].abs() < 30e-6, "au-dessus, les deux oreilles entendent ensemble");
}

/// Là où la sphère entend trois fois la même chose, la tête mesurée entend trois sources.
#[test]
fn front_back_and_above_sound_different() {
    const BANDS: [f64; 4] = [2000.0, 4000.0, 8000.0, 16_000.0];
    let colour = |output, azimuth, elevation| {
        let ear = &one(output, azimuth, elevation)[0];
        BANDS.map(|band| level(ear, band) - level(ear, 500.0))
    };
    let apart = |output, (azimuth, elevation)| {
        let [a, b] = [colour(output, 0.0, 0.0), colour(output, azimuth, elevation)];
        a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
    };
    for direction in [(180.0, 0.0), (0.0, 60.0)] {
        assert!(apart(Output::Sphere, direction) < 0.01);
        assert!(apart(Output::Headphones, direction) > 5.0, "{direction:?} : {}", apart(Output::Headphones, direction));
    }
    // Derrière, le pavillon fait écran : l'aigu y est plus faible.
    assert!(colour(Output::Headphones, 180.0, 0.0)[3] < colour(Output::Headphones, 0.0, 0.0)[3] - 5.0);
    // Derrière à gauche reste à gauche.
    assert!(from(Output::Headphones, 150.0, 500.0).itd_s > 200e-6);
}

/// Une source de face garde son niveau et son équilibre, au creux du pavillon vers 8 kHz près.
#[test]
fn a_frontal_source_keeps_its_balance() {
    let [head, flat] = [Output::Headphones, Output::Speakers].map(|output| one(output, 0.0, 0.0).into_iter().next().unwrap());
    for band in [63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0] {
        let change = level(&head, band) - level(&flat, band);
        assert!(change.abs() < 3.0, "{band} Hz : {change:.1} dB");
    }
}

/// La comparaison ne doit pas faire gagner la plus forte.
#[test]
fn both_heads_play_at_the_same_level() {
    let pink = |output, azimuth, elevation| {
        let ears = one(output, azimuth, elevation);
        let energy = |band: f64| ears.iter().map(|e| 10f64.powf(level(e, band) / 10.0)).sum::<f64>();
        10.0 * [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0].map(energy).iter().sum::<f64>().log10()
    };
    for (azimuth, elevation) in [(0.0, 0.0), (35.0, 10.0), (90.0, 0.0), (180.0, 30.0)] {
        let change = pink(Output::Headphones, azimuth, elevation) - pink(Output::Sphere, azimuth, elevation);
        assert!(change.abs() < 0.5, "{azimuth}°, {elevation}° : {change:.2} dB");
    }
}

/// Rien ne simule l'effet Haas : la seconde arrivée garde son instant et son niveau.
#[test]
fn a_late_arrival_is_neither_moved_nor_softened() {
    for (output, ms) in [Output::Headphones, Output::Sphere].into_iter().flat_map(|o| [1, 10, 30, 80].map(|ms| (o, ms))) {
        let mut late = cabinet("b", -30.0, 0.0, 10.0, f64::from(ms) / 1000.0);
        late.matrix = Matrix(vec![Feed { channel: Channel::R, gain_db: 0.0 }]);
        let heard = listen(&scene(vec![cabinet("a", 30.0, 0.0, 10.0, 0.0), late]), HERE, output, None, RATE).unwrap();
        // Une enceinte par canal, en miroir : la seconde est la première, oreilles échangées.
        let [first, second] = [&heard.channels[0].ears, &heard.channels[1].ears];
        let shift = ms as usize * RATE as usize / 1000;
        for ear in [0, 1] {
            let same = first[ear].iter().zip(&second[1 - ear][shift..]).all(|(a, b)| (a - b).abs() < 1e-5);
            assert!(same, "{ms} ms : la seconde arrivée a changé");
        }
    }
}

/// Alignées, deux sources de polarités et de retards différents arrivent ensemble et s'ajoutent.
#[test]
fn perfect_alignment_is_heard() {
    let mut far = cabinet("loin", 30.0, 0.0, 25.0, 0.015);
    far.sources[0].gain = -2.5;
    let mut both = scene(vec![cabinet("près", -30.0, 0.0, 10.0, 0.0), far]);
    both.phase = Phase::Ideal;
    let all = arrivals(&both, HERE, None).unwrap();
    assert!(all.iter().all(|a| a.delay_s.abs() < 1e-9));
    let peak = |s: &SoundScene| {
        let h = listen(s, HERE, Output::Speakers, None, RATE).unwrap().channels.swap_remove(0).ears;
        let mono: Vec<f32> = h[0].iter().zip(&h[1]).map(|(a, b)| a + b).collect();
        (0..mono.len()).max_by(|a, b| mono[*a].abs().total_cmp(&mono[*b].abs())).map(|i| (i, mono[i])).unwrap()
    };
    let (at, height) = peak(&both);
    assert!((at as f64 / f64::from(RATE) - grappe_acoustics::listening::LEAD_S).abs() < 0.001 && height > 0.0, "{at} {height}");
}

/// Par côté : les retards réglés s'oublient, l'écart de distance entre gauche et droite reste,
/// et le mono suit le côté le plus proche.
#[test]
fn the_ideal_phase_by_side_keeps_the_stereo_image() {
    let on = |id, azimuth, r, delay, feeds: &[Channel]| {
        let mut c = cabinet(id, azimuth, 0.0, r, delay);
        c.matrix = Matrix(feeds.iter().map(|&channel| Feed { channel, gain_db: 0.0 }).collect());
        c
    };
    let mut all = scene(vec![
        on("gauche", 40.0, 10.0, 0.004, &[Channel::L]), on("gauche 2", 45.0, 13.0, 0.0, &[Channel::L]),
        on("droite", -40.0, 17.0, 0.0, &[Channel::R]), on("sub", 0.0, 12.0, 0.020, &[Channel::L, Channel::R]),
    ]);
    all.phase = Phase::Sides;
    let speed = all.atmosphere.speed_of_sound();
    for a in arrivals(&all, HERE, None).unwrap() {
        let wanted = if a.id == "droite" { 7.0 / speed } else { 0.0 };
        assert!((a.delay_s - wanted).abs() < 1e-9, "{} : {}", a.id, a.delay_s);
    }
}
