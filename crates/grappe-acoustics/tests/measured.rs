//! Les relevés corrigent le ballon fabriqué là où ils existent, et rien ailleurs.

mod common;

use glam::DVec3;
use grappe_acoustics::measured::Measured;
use grappe_acoustics::model::Model;
use grappe_acoustics::sheet::SpeakerAcousticsModel;
use grappe_acoustics::source::{Balloons, Mouth, Pattern, PlacedSource, Radiator};
use grappe_loudspeaker::set::{Levels, Reader};
use grappe_loudspeaker::{Level, MeasurementSet, Mic, SpeakerData, Symmetry};
use std::io::Cursor;

macro_rules! assets {
    ($path:literal) => {
        concat!("../../../", $path)
    };
}

type Raw = (Vec<Mic>, Levels);

fn sheet(cca: bool) -> SpeakerAcousticsModel {
    let raw = if cca { include_str!(assets!("pieces/sa303/speakers/sa303-cca.json")) } else { include_str!(assets!("pieces/sa303/speakers/sa303-isophase.json")) };
    let sheet: serde_json::Value = serde_json::from_str(raw).unwrap();
    serde_json::from_value(sheet["acoustics"].clone()).unwrap()
}

macro_rules! set {
    ($path:literal) => {{
        let mut file = Reader::open(Cursor::new(&include_bytes!(assets!($path))[..])).unwrap();
        (file.mics().unwrap(), file.levels().unwrap())
    }};
}

/// Le dossier livré, sa coupe verticale et l'horizontale.
fn shipped(cca: bool) -> (SpeakerData, [Raw; 2]) {
    let (json, sets) = if cca {
        (include_str!(assets!("pieces/sa303/speaker-data/sa303-cca/speaker.json")), [
            set!("pieces/sa303/speaker-data/sa303-cca/measurements/guide-20deg-vertical.set"),
            set!("pieces/sa303/speaker-data/sa303-cca/measurements/guide-isophase-horizontal.set"),
        ])
    } else {
        (include_str!(assets!("pieces/sa303/speaker-data/sa303-isophase/speaker.json")), [
            set!("pieces/sa303/speaker-data/sa303-isophase/measurements/guide-isophase-vertical.set"),
            set!("pieces/sa303/speaker-data/sa303-isophase/measurements/guide-isophase-horizontal.set"),
        ])
    };
    (serde_json::from_str(json).unwrap(), sets)
}

fn prepared(cca: bool, data: &SpeakerData, sets: &[Raw; 2]) -> Measured {
    let open = |set: &MeasurementSet| Ok(sets[usize::from(set.id.ends_with("horizontal"))].clone());
    Measured::new(pattern(cca), data, open).unwrap().unwrap()
}

fn pattern(cca: bool) -> Pattern {
    Pattern::Guide(Mouth::from_model(&sheet(cca)).unwrap())
}

/// Le ballon fabriqué avec ces relevés.
fn balloon_of(pattern: Pattern, measured: &Measured) -> Balloons {
    common::made(&common::recipe(pattern, None, Some(measured)))
}

/// Énergie d'une enceinte en un point : son ballon, ou à défaut le modèle de sa fiche.
fn energy(pattern: Pattern, balloons: Option<&Balloons>, f: f64, point: DVec3) -> f64 {
    let Some(balloons) = balloons else { return Model::new(pattern, None, f, 343.2).pressure(point).norm_sqr() };
    let source = PlacedSource {
        origin: DVec3::ZERO, center: DVec3::ZERO, forward: DVec3::X, up: DVec3::Z, balloons, pattern, gain: 1.0, delay_s: 0.0, band_hz: None,
    };
    Radiator::new(source, f, 343.2, 0.0).pressure(point).norm_sqr()
}

/// Niveau au tiers d'octave par rapport à l'axe, dB.
fn off_axis(pattern: Pattern, balloons: Option<&Balloons>, f: f64, direction: DVec3, distance: f64) -> f64 {
    let third = |d: DVec3| -> f64 {
        (-4..=4)
            .map(|i: i32| {
                let weight = if i.abs() == 4 { 0.5 } else { 1.0 };
                weight * energy(pattern, balloons, f * 2f64.powf(f64::from(i) / 24.0), d * distance)
            })
            .sum()
    };
    10.0 * (third(direction) / third(DVec3::X)).log10()
}

fn above(deg: f64) -> DVec3 {
    let (s, c) = deg.to_radians().sin_cos();
    DVec3::new(c, 0.0, s)
}

/// Le relevé au tiers d'octave, déjà ramené à l'axe.
fn third(levels: &Levels, f: f64, position: usize) -> f64 {
    let centre = levels.frequencies_hz.iter().position(|hz| (f64::from(*hz) / f - 1.0).abs() < 1e-3).unwrap();
    let mut sum = (0.0, 0.0);
    for b in centre - 4..=(centre + 4).min(levels.frequencies_hz.len() - 1) {
        let weight = if b.abs_diff(centre) == 4 { 0.5 } else { 1.0 };
        sum = (sum.0 + weight * 10f64.powf(f64::from(levels.band(b)[position]) / 10.0), sum.1 + weight);
    }
    10.0 * (sum.0 / sum.1).log10()
}

const THIRDS: [f64; 14] = [
    -3.0, -2.0, -1.0, 0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0,
];

/// Écart quadratique au relevé, sur les positions demandées et au-dessus de −20 dB.
fn error(cca: bool, balloons: Option<&Balloons>, raw: &Raw, wanted: impl Fn(&Mic) -> bool) -> f64 {
    let mut sum = (0.0, 0.0);
    for k in THIRDS {
        let f = 1000.0 * 2f64.powf(k / 3.0);
        for (i, mic) in raw.0.iter().enumerate().filter(|(_, m)| wanted(m)) {
            let expected = third(&raw.1, f, i);
            if expected > -20.0 {
                let got = off_axis(pattern(cca), balloons, f, mic.direction(), 1000.0);
                sum = (sum.0 + (got - expected).powi(2), sum.1 + 1.0);
            }
        }
    }
    f64::sqrt(sum.0 / sum.1)
}

#[test]
fn the_shipped_boxes_reproduce_their_simulations() {
    for cca in [false, true] {
        let (data, sets) = shipped(cca);
        let balloons = balloon_of(pattern(cca), &prepared(cca, &data, &sets));
        for (raw, plane) in sets.iter().zip(["verticale", "horizontale"]) {
            let (before, after) = (error(cca, None, raw, |_| true), error(cca, Some(&balloons), raw, |_| true));
            println!("CCA {cca}, {plane} : {before:.2} dB, puis {after:.2} dB");
            // Le grave omnidirectionnel, absent de la simulation, pèse encore à 500 Hz. Et entre
            // deux positions la correction est lissée : la CCA, aux lobes serrés, y perd un peu ici
            // et y gagne là où rien n'est relevé (test suivant).
            assert!(before > 1.3 && after < if cca { 2.4 } else { 0.95 }, "CCA {cca}, {plane} : {before:.2} dB, puis {after:.2} dB");
        }
    }
}

/// La vraie question : que vaut la correction là où on n'a pas mesuré ? On cache
/// une position sur deux et on la compare à ce qui en est prédit.
#[test]
fn the_correction_also_helps_between_the_measured_positions() {
    for cca in [false, true] {
        let (data, sets) = shipped(cca);
        let raw = sets[0].clone();
        let kept: Vec<usize> = (0..raw.0.len()).filter(|i| raw.0[*i].plateau_deg % 10.0 == 0.0).collect();
        let mut half = raw.clone();
        half.0 = kept.iter().map(|i| raw.0[*i]).collect();
        half.1.positions = kept.len();
        half.1.db = (0..raw.1.frequencies_hz.len()).flat_map(|b| kept.iter().map(|i| raw.1.band(b)[*i]).collect::<Vec<_>>()).collect();
        let balloons = balloon_of(pattern(cca), &prepared(cca, &data, &[half, sets[1].clone()]));
        let hidden = |m: &Mic| m.plateau_deg % 10.0 != 0.0;
        let (before, after) = (error(cca, None, &raw, hidden), error(cca, Some(&balloons), &raw, hidden));
        println!("CCA {cca}, positions cachées : {before:.2} dB, puis {after:.2} dB");
        assert!(after < before * if cca { 0.65 } else { 0.5 }, "CCA {cca} : {before:.2} dB, puis {after:.2} dB");
    }
}

#[test]
fn a_shipped_box_keeps_its_axis_and_what_is_outside_the_measured_band() {
    let (data, sets) = shipped(true);
    let balloons = balloon_of(pattern(true), &prepared(true, &data, &sets));
    let at = |m, f: f64, d: DVec3| energy(pattern(true), m, f, d * 30.0);
    for (f, direction) in [(2000.0, DVec3::X), (8000.0, DVec3::X), (8000.0, -DVec3::X), (300.0, above(10.0)), (300.0, DVec3::Y)] {
        assert!((at(Some(&balloons), f, direction) / at(None, f, direction) - 1.0).abs() < 0.01, "{f} Hz, {direction}");
    }
}

fn one_set(symmetry: Symmetry, far_field: bool, level: Level) -> SpeakerData {
    let mut data = SpeakerData::new("sa303-isophase", DVec3::X * 350.0);
    data.measurements.push(MeasurementSet {
        id: "m".into(), name: "essai".into(), origin_id: "front".into(), level, way: "Complet".into(), symmetry,
        source: String::new(), positions: 0, band_hz: [100.0, 16_000.0], has_phase: false,
        prediction_hz: Some([100.0, 16_000.0]), far_field, axis: None, simulated: false,
    });
    data
}

/// Un relevé fabriqué : 1/24 d'octave de 500 Hz à 2 kHz.
fn made(mics: Vec<Mic>, db: impl Fn(&Mic, f64) -> f64) -> Raw {
    let frequencies_hz: Vec<f32> = (-24..=24).map(|k| (1000.0 * 2f64.powf(f64::from(k) / 24.0)) as f32).collect();
    let values = frequencies_hz.iter().flat_map(|f| mics.iter().map(|m| db(m, f64::from(*f)) as f32).collect::<Vec<_>>()).collect();
    let levels = Levels { frequencies_hz, positions: mics.len(), db: values, phases_deg: None };
    (mics, levels)
}

fn balloon(rolls: std::ops::Range<i32>) -> Vec<Mic> {
    rolls.step_by(10).flat_map(|r| (0..=36).map(move |p| Mic::new(f64::from(p) * 5.0, f64::from(r), 3.0))).collect()
}

/// Une enceinte plus serrée à droite qu'à gauche : seul un ballon sans symétrie
/// peut le dire, et la loi horizontale provisoire doit s'effacer devant lui.
#[test]
fn a_lopsided_balloon_replaces_the_provisional_horizontal_law() {
    let lopsided = |azimuth: f64| if azimuth < 0.0 { -azimuth / 3.0 } else { azimuth / 6.0 };
    let azimuth = |d: DVec3| d.y.atan2(d.x).to_degrees() * d.x.hypot(d.y);
    let guide = pattern(false);
    // Le niveau dans l'axe est quelconque : tout y est ramené.
    let raw = made(balloon(0..360), |m, f| {
        let d = m.direction();
        let vertical = off_axis(guide, None, f, DVec3::new(d.x.hypot(d.y), 0.0, d.z), 3.0);
        104.0 + vertical - lopsided(azimuth(d))
    });
    let data = one_set(Symmetry::None, false, Level::Spl { input_volts: 2.83 });
    let balloons = balloon_of(guide, &Measured::new(guide, &data, |_| Ok(raw.clone())).unwrap().unwrap());
    for deg in [-60.0f64, -33.0, 12.0, 47.0] {
        let (s, c) = deg.to_radians().sin_cos();
        let got = off_axis(guide, Some(&balloons), 1000.0, DVec3::new(c, s, 0.0), 40.0);
        assert!((got + lopsided(deg)).abs() < 0.4, "{deg}° : {got:.2} pour {:.2}", -lopsided(deg));
    }
}

/// Un micro à 3 m n'est pas en champ lointain d'un guide de 48 cm. Un relevé que
/// le modèle explique entièrement ne doit rien corriger, à aucune distance.
#[test]
fn a_close_microphone_is_compared_with_the_model_at_the_same_distance() {
    let guide = pattern(false);
    let cut: Vec<Mic> = (-18..=18).map(|p| Mic::new(f64::from(p) * 5.0, 90.0, 1.0)).collect();
    let single = |f: f64, d: DVec3| energy(guide, None, f, d);
    let raw = made(cut, |m, f| 10.0 * single(f, m.direction()).log10());
    let gap = |far_field| {
        let data = one_set(Symmetry::None, far_field, Level::Relative);
        let balloons = balloon_of(guide, &Measured::new(guide, &data, |_| Ok(raw.clone())).unwrap().unwrap());
        let at = |m| off_axis(guide, m, 1500.0, above(20.0), 25.0);
        (at(Some(&balloons)) - at(None)).abs()
    };
    assert!(gap(false) < 0.05, "{:.2}", gap(false));
    assert!(gap(true) > 0.5, "{:.2}", gap(true));
}

#[test]
fn unmeasured_positions_and_unused_sets_change_nothing() {
    let guide = pattern(false);
    let raw = made(balloon(0..360), |m, _| if m.plateau_deg == 0.0 { 0.0 } else { f64::NAN });
    let mut data = one_set(Symmetry::None, false, Level::Relative);
    let balloons = balloon_of(guide, &Measured::new(guide, &data, |_| Ok(raw.clone())).unwrap().unwrap());
    let at = |m| energy(guide, m, 1000.0, DVec3::new(8.0, 5.0, 2.0));
    assert!((at(Some(&balloons)) / at(None) - 1.0).abs() < 0.01);
    data.measurements[0].prediction_hz = None;
    assert!(Measured::new(guide, &data, |_| unreachable!("rien à lire")).unwrap().is_none());
    // Des dB SPL sans mesure dans l'axe : rien à quoi les ramener.
    let mut data = one_set(Symmetry::None, false, Level::Spl { input_volts: 1.0 });
    data.measurements[0].name = "sans axe".into();
    let raw = made(vec![Mic::new(30.0, 0.0, 1.0)], |_, _| 90.0);
    assert!(Measured::new(guide, &data, |_| Ok(raw.clone())).unwrap_err().contains("sans axe"));
}
