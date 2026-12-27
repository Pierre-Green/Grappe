//! Le moteur face à des solutions exactes, en champ libre.

use glam::{DQuat, DVec3};
use grappe_acoustics::balloons::balloon::{Capture, Grid, Raw, Symmetry};
use grappe_acoustics::balloons::filter::Filter;
use grappe_acoustics::balloons::virtual_mic::{piston, Ideal};
use grappe_acoustics::balloons::{level_db, Air, Atmosphere, Balloon, Complex, Drive, Field, Loudspeaker, Source};
use std::f64::consts::{PI, TAU};

const DRY: Air = Air { atmosphere: Atmosphere { temperature_c: 20.0, humidity_pct: 50.0, pressure_kpa: 101.325 }, absorption: false };
const REAL: Air = Air { absorption: true, ..DRY };

fn thirds(from: i32, to: i32) -> Vec<f64> {
    (from..=to).map(|i| 1000.0 * 10f64.powf(i as f64 / 10.0)).collect()
}

/// Une source relevée par le banc virtuel, puis lue comme un vrai relevé.
fn measured(ideal: Ideal, grid: Grid, distance_m: f64, frequencies: &[f64], air: Air) -> Source {
    let values = ideal.record(&grid, distance_m, frequencies, &air);
    source(ideal, grid, Symmetry::None, distance_m, frequencies, air, &values, ideal.position)
}

#[allow(clippy::too_many_arguments)]
fn source(ideal: Ideal, grid: Grid, symmetry: Symmetry, distance_m: f64, frequencies: &[f64], air: Air, values: &[[f32; 2]], position: DVec3) -> Source {
    let absorption: Vec<f64> = frequencies.iter().map(|f| air.absorption_db_per_m(*f)).collect();
    let capture = Capture::Sphere { center: -position, distance_m, removed_delay_s: distance_m / air.speed() };
    let raw = Raw { grid, symmetry, capture, speed: air.speed(), frequencies, absorption: &absorption, values };
    Source {
        id: "s".into(), input: "in".into(), position, orientation: DQuat::IDENTITY, polarity: 1.0, band_hz: None,
        size_m: Some(2.0 * ideal.radius_m), passive: vec![Some(Complex::ONE); frequencies.len()],
        balloon: Balloon::new(&raw, frequencies).unwrap(),
    }
}

fn speaker(sources: Vec<Source>) -> Loudspeaker {
    Loudspeaker { id: "e".into(), variant: None, fingerprint: String::new(), synthetic: true, absolute: true, sources, notes: vec![] }
}

fn monopole(frequencies: &[f64]) -> Loudspeaker {
    speaker(vec![measured(Ideal { position: DVec3::ZERO, radius_m: 0.0 }, Grid::full(10.0), 4.0, frequencies, DRY)])
}

fn one(_: &str) -> Result<Drive, String> {
    Ok(Drive::volts(1.0))
}

fn pressures(field: &Field, points: &[DVec3]) -> Vec<Vec<Complex>> {
    field.pressures(points).into_iter().map(|r| r.pressure.into_iter().map(|p| p.expect("résultat inconnu")).collect()).collect()
}

/// Écart maximal, dB et degrés.
fn error(found: Complex, exact: Complex) -> (f64, f64) {
    let ratio = found / exact;
    (20.0 * ratio.norm().log10().abs(), ratio.arg().to_degrees().abs())
}

fn close(found: Complex, exact: Complex, db: f64, degrees: f64, what: &str) {
    let (a, b) = error(found, exact);
    assert!(a < db && b < degrees, "{what} : {a:.4} dB, {b:.4}°");
}

#[test]
fn a_monopole_loses_6_db_per_doubling() {
    let f = [100.0, 1000.0, 10_000.0];
    let m = monopole(&f);
    let mut field = Field::new(&f, DRY);
    field.place(&m, DVec3::ZERO, DQuat::IDENTITY, one).unwrap();
    let points: Vec<DVec3> = (0..6).map(|i| DVec3::new(0.6, 0.64, 0.48) * 2f64.powi(i)).collect();
    let p = pressures(&field, &points);
    // 1 Pa à 1 m : 93,98 dB.
    assert!((level_db(p[0][0]) - 93.9794).abs() < 1e-3);
    for i in 0..f.len() {
        for pair in p.windows(2) {
            let step = level_db(pair[1][i]) - level_db(pair[0][i]);
            assert!((step + 6.0206).abs() < 1e-4, "{step}");
        }
    }
}

#[test]
fn two_monopoles_add_and_cancel_where_they_should() {
    let f = [500.0, 2000.0];
    let (m, spacing) = (monopole(&f), 1.0);
    let mut field = Field::new(&f, DRY);
    for y in [-spacing / 2.0, spacing / 2.0] {
        field.place(&m, DVec3::new(0.0, y, 0.0), DQuat::IDENTITY, one).unwrap();
    }
    // Sur l'axe : en phase, le double d'un seul.
    let on_axis = DVec3::new(30.0, 0.0, 0.0);
    let single = 1.0 / DVec3::new(30.0, 0.5, 0.0).length();
    for p in &pressures(&field, &[on_axis])[0] {
        assert!((20.0 * (p.norm() / single).log10() - 6.0206).abs() < 1e-4);
    }
    // Points à distances d1 et d2 choisies : d2 − d1 = (n + ½)λ, creux ; nλ, somme.
    for (i, f) in f.iter().enumerate() {
        let wavelength = DRY.speed() / f;
        let mut half_waves = 1.0;
        while half_waves * wavelength / 2.0 < spacing {
            let (d1, d2) = (20.0, 20.0 + half_waves * wavelength / 2.0);
            let y = (d2 * d2 - d1 * d1) / (2.0 * spacing);
            let x = (d1 * d1 - (y - spacing / 2.0_f64).powi(2)).sqrt();
            let p = pressures(&field, &[DVec3::new(x, y, 0.0)])[0][i].norm();
            let exact = if half_waves % 2.0 == 1.0 { 1.0 / d1 - 1.0 / d2 } else { 1.0 / d1 + 1.0 / d2 };
            assert!((p - exact).abs() < 1e-6, "{f} Hz, {half_waves} demi-ondes : {p} au lieu de {exact}");
            half_waves += 1.0;
        }
    }
}

#[test]
fn a_piston_follows_its_bessel_function() {
    // Valeurs de table de 2·J1(x)/x, pour ne pas comparer la fonction à elle-même.
    for (x, exact) in [(1.0, 0.880_101_171_5), (3.0, 0.226_039_305_7), (3.831_705_97, 0.0), (10.0, 0.008_694_549_2)] {
        assert!((piston(x) - exact).abs() < 1e-8, "{x} : {}", piston(x));
    }
    let f = [500.0, 2000.0, 8000.0];
    let ideal = Ideal { position: DVec3::ZERO, radius_m: 0.1 };
    let m = speaker(vec![measured(ideal, Grid::full(2.0), 8.0, &f, DRY)]);
    let mut field = Field::new(&f, DRY);
    field.place(&m, DVec3::ZERO, DQuat::IDENTITY, one).unwrap();
    // Entre les points de la grille, et hors des plans principaux.
    for angle in (0..90).map(|a| (a as f64 + 0.7).to_radians()) {
        let d = DVec3::new(angle.cos(), angle.sin() * 0.6, angle.sin() * 0.8);
        let p = &pressures(&field, &[d * 50.0])[0];
        for (i, f) in f.iter().enumerate() {
            let exact = piston(TAU * f / DRY.speed() * 0.1 * angle.sin()).abs() / 50.0;
            // Rapporté au niveau dans l'axe : un zéro n'a pas d'erreur en dB.
            assert!((p[i].norm() - exact).abs() * 50.0 < 1e-3, "{f} Hz, {}°", angle.to_degrees());
        }
    }
}

#[test]
fn a_line_of_monopoles_has_its_array_factor() {
    let f = thirds(-10, 10);
    let (m, n, spacing) = (monopole(&f), 8, 0.35);
    let mut field = Field::new(&f, DRY);
    for i in 0..n {
        field.place(&m, DVec3::new(0.0, 0.0, (i as f64 - (n - 1) as f64 / 2.0) * spacing), DQuat::IDENTITY, one).unwrap();
    }
    let far = 1e5;
    for step in 0..60 {
        let angle = (step as f64 * 1.37).to_radians();
        let p = &pressures(&field, &[DVec3::new(angle.cos(), 0.0, angle.sin()) * far])[0];
        for (i, f) in f.iter().enumerate() {
            let x = PI * f / DRY.speed() * spacing * angle.sin();
            let exact = if x.sin().abs() < 1e-9 { n as f64 } else { ((n as f64 * x).sin() / x.sin()).abs() };
            assert!((p[i].norm() * far - exact).abs() < 2e-3, "{f:.0} Hz, {step} : {} au lieu de {exact}", p[i].norm() * far);
        }
    }
}

#[test]
fn moving_the_whole_scene_changes_nothing() {
    let f = thirds(-10, 12);
    let ideal = |y, radius_m| Ideal { position: DVec3::new(0.1, y, 0.05), radius_m };
    let m = speaker(vec![measured(ideal(0.4, 0.15), Grid::full(5.0), 8.0, &f, REAL), measured(ideal(-0.4, 0.05), Grid::full(5.0), 8.0, &f, REAL)]);
    let poses = [(DVec3::ZERO, DQuat::IDENTITY), (DVec3::new(-0.1, 0.0, -0.55), DQuat::from_rotation_y(0.18)), (DVec3::new(0.3, 4.0, 1.0), DQuat::from_rotation_z(-0.4))];
    let points: Vec<DVec3> = (0..50).map(|i| DVec3::new(4.0 + i as f64, (i as f64 * 1.7).sin() * 6.0, (i as f64).cos() * 3.0)).collect();
    let run = |turn: DQuat, shift: DVec3| {
        let mut field = Field::new(&f, REAL);
        for (p, q) in poses {
            field.place(&m, turn * p + shift, turn * q, one).unwrap();
        }
        pressures(&field, &points.iter().map(|p| turn * *p + shift).collect::<Vec<_>>())
    };
    let here = run(DQuat::IDENTITY, DVec3::ZERO);
    let there = run(DQuat::from_euler(glam::EulerRot::ZYX, 1.1, -0.6, 2.3), DVec3::new(120.0, -35.0, 8.0));
    let largest = here.iter().flatten().map(|p| p.norm()).fold(0.0, f64::max);
    for (a, b) in here.iter().flatten().zip(there.iter().flatten()) {
        assert!((a - b).norm() < 1e-6 * largest);
    }
}

/// Une source décentrée tournée autour du centre de la caisse : la phase de son ballon
/// contient déjà le décalage, et le micro n'est pas à l'infini.
#[test]
fn an_offset_source_is_found_back() {
    let f = thirds(-13, 13);
    let ideal = Ideal { position: DVec3::new(0.1, 0.425, -0.2), radius_m: 0.0 };
    let points: Vec<DVec3> = (0..80).map(|i| {
        let (a, b) = (i as f64 * 0.61, i as f64 * 0.37);
        DVec3::new(a.cos() * b.cos(), a.sin() * b.cos(), b.sin()) * (3.0 + i as f64)
    }).collect();
    let run = |position: DVec3| {
        let values = ideal.record(&Grid::full(5.0), 4.0, &f, &REAL);
        let m = speaker(vec![source(ideal, Grid::full(5.0), Symmetry::None, 4.0, &f, REAL, &values, position)]);
        let mut field = Field::new(&f, REAL);
        field.place(&m, DVec3::ZERO, DQuat::IDENTITY, one).unwrap();
        pressures(&field, &points)
    };
    let worst = |found: Vec<Vec<Complex>>| {
        found.iter().zip(&points).flat_map(|(line, p)| line.iter().zip(&f).map(|(v, f)| error(*v, ideal.pressure(*p, *f, &REAL))))
            .fold((0.0f64, 0.0f64), |w, e| (w.0.max(e.0), w.1.max(e.1)))
    };
    let (db, degrees) = worst(run(ideal.position));
    assert!(db < 1e-3 && degrees < 0.01, "{db} dB, {degrees}°");
    // Témoin : la position ignorée, tout s'effondre dans l'aigu.
    let (db, degrees) = worst(run(DVec3::ZERO));
    assert!(db > 3.0 && degrees > 90.0, "{db} dB, {degrees}°");
}

#[test]
fn symmetry_only_copies_what_was_declared() {
    let f = [1000.0, 4000.0];
    let ideal = Ideal { position: DVec3::ZERO, radius_m: 0.1 };
    let quarter = Grid { roll_step: 10.0, roll_count: 10, ..Grid::full(5.0) };
    let axial = Grid { roll_step: 360.0, roll_count: 1, ..Grid::full(5.0) };
    let point = [DVec3::new(10.0, -4.0, -3.0)];
    let run = |grid: Grid, symmetry| {
        let values = ideal.record(&grid, 8.0, &f, &DRY);
        let m = speaker(vec![source(ideal, grid, symmetry, 8.0, &f, DRY, &values, DVec3::ZERO)]);
        let mut field = Field::new(&f, DRY);
        field.place(&m, DVec3::ZERO, DQuat::IDENTITY, one).unwrap();
        field.pressures(&point).remove(0).pressure
    };
    for (grid, symmetry) in [(quarter, Symmetry::Quarter), (axial, Symmetry::Axial)] {
        for (p, f) in run(grid, symmetry).iter().zip(&f) {
            close(p.unwrap(), ideal.pressure(point[0], *f, &DRY), 0.02, 0.1, "symétrie");
        }
    }
    // Un quart mesuré sans symétrie déclarée : ailleurs, on ne sait pas.
    assert!(run(quarter, Symmetry::None).iter().all(Option::is_none));
    // Une symétrie qui ne suffit pas à couvrir.
    assert!(run(quarter, Symmetry::LeftRight).iter().all(Option::is_none));
}

#[test]
fn unknown_never_becomes_silence() {
    let f = [500.0, 1000.0, 2000.0];
    let point = [DVec3::new(10.0, 0.0, 0.0)];
    let result = |m: &Loudspeaker, wanted: &[f64], drive: Drive| {
        let mut field = Field::new(wanted, DRY);
        field.place(m, DVec3::ZERO, DQuat::IDENTITY, |_| Ok(drive.clone())).unwrap();
        field.pressures(&point).remove(0).pressure
    };
    // Hors des fréquences mesurées.
    let ideal = Ideal { position: DVec3::ZERO, radius_m: 0.0 };
    let grid = Grid::full(10.0);
    let values = ideal.record(&grid, 4.0, &f, &DRY);
    let raw = Raw { grid, symmetry: Symmetry::None, capture: Capture::Sphere { center: DVec3::ZERO, distance_m: 4.0, removed_delay_s: 4.0 / DRY.speed() }, speed: DRY.speed(), frequencies: &f, absorption: &[0.0; 3], values: &values };
    let wanted = [250.0, 700.0, 4000.0];
    let mut m = monopole(&wanted);
    m.sources[0].balloon = Balloon::new(&raw, &wanted).unwrap();
    let known = |p: Vec<Option<Complex>>| p.iter().map(Option::is_some).collect::<Vec<_>>();
    assert_eq!(known(result(&m, &wanted, Drive::volts(1.0))), [false, true, false]);
    // Coupée : on sait qu'elle se tait. Bande déclarée : idem hors bande.
    assert_eq!(result(&m, &wanted, Drive::volts(0.0)), vec![Some(Complex::ZERO); 3]);
    m.sources[0].band_hz = Some([600.0, 3000.0]);
    assert_eq!(known(result(&m, &wanted, Drive::volts(1.0))), [true, true, true]);
    // Passif inconnu à une fréquence.
    m.sources[0].passive[1] = None;
    assert_eq!(known(result(&m, &wanted, Drive::volts(1.0))), [true, false, true]);

    // Une direction jamais mesurée, face au point.
    let mut holed = values.clone();
    holed[..36 * 3].fill([f32::NAN; 2]);
    let raw = Raw { values: &holed, ..raw };
    let mut m = monopole(&f);
    m.sources[0].balloon = Balloon::new(&raw, &f).unwrap();
    assert_eq!(known(result(&m, &f, Drive::volts(1.0))), [false; 3]);
    // Un relevé à moitié rempli est un défaut, pas un trou.
    let mut torn = holed.clone();
    torn[0] = [1.0, 0.0];
    assert!(Balloon::new(&Raw { values: &torn, ..raw }, &f).is_err());
}

#[test]
fn the_drive_is_applied_in_amplitude_and_phase() {
    let f = [100.0, 1000.0];
    let m = monopole(&f);
    let point = [DVec3::new(5.0, 0.0, 0.0)];
    let run = |drive: Drive| {
        let mut field = Field::new(&f, DRY);
        field.place(&m, DVec3::ZERO, DQuat::IDENTITY, |_| Ok(drive.clone())).unwrap();
        pressures(&field, &point).remove(0)
    };
    let base = run(Drive::volts(1.0));
    let taps = Filter::Fir { sample_rate_hz: 48_000.0, taps: vec![0.0, 0.0, 0.5] };
    let changed = run(Drive { voltage_v: 2.0, gain_db: -6.0, delay_s: 0.7e-3, inverted: true, filters: vec![taps] });
    for ((a, b), f) in base.iter().zip(&changed).zip(&f) {
        let gain = -2.0 * 10f64.powf(-0.3) * 0.5;
        close(*b, a * gain * Complex::from_polar(1.0, -TAU * f * (0.7e-3 + 2.0 / 48_000.0)), 1e-6, 1e-4, "réglage");
    }
    // Passe-bas du premier ordre bilinéaire : −3,01 dB et −45° à la coupure.
    let k = (PI * 1000.0 / 48_000.0_f64).tan();
    let low = Filter::Biquads { sample_rate_hz: 48_000.0, gain: 1.0, delay_s: 0.0, sections: vec![[k / (1.0 + k), k / (1.0 + k), 0.0, (k - 1.0) / (k + 1.0), 0.0]] };
    close(low.response(1000.0).unwrap(), Complex::from_polar(0.5f64.sqrt(), -PI / 4.0), 1e-9, 1e-7, "passe-bas");
    assert_eq!(low.response(30_000.0), None);
}

#[test]
fn air_takes_its_share_once() {
    // Relevée à 8 m dans l'air, rejouée à 40 m : l'absorption de la mesure est retirée.
    let f = [1000.0, 8000.0, 16_000.0];
    let ideal = Ideal { position: DVec3::ZERO, radius_m: 0.0 };
    let m = speaker(vec![measured(ideal, Grid::full(10.0), 8.0, &f, REAL)]);
    let mut field = Field::new(&f, REAL);
    field.place(&m, DVec3::ZERO, DQuat::IDENTITY, one).unwrap();
    let p = &pressures(&field, &[DVec3::new(40.0, 0.0, 0.0)])[0];
    for (p, f) in p.iter().zip(&f) {
        let lost = -20.0 * (p.norm() * 40.0).log10();
        assert!((lost - 40.0 * REAL.absorption_db_per_m(*f)).abs() < 1e-4);
    }
}

#[test]
fn points_too_close_are_flagged() {
    let f = [1000.0, 10_000.0];
    let m = speaker(vec![measured(Ideal { position: DVec3::ZERO, radius_m: 0.232 }, Grid::full(5.0), 8.0, &f, DRY)]);
    let mut field = Field::new(&f, DRY);
    field.place(&m, DVec3::ZERO, DQuat::IDENTITY, one).unwrap();
    // 2D²/λ pour 464 mm : 10,05 m à 8 kHz.
    let limit = field.pressures(&[DVec3::new(10.0, 0.0, 0.0)])[0].far_field_up_to_hz.unwrap();
    assert!((limit - 7970.0).abs() < 10.0, "{limit}");
    let mut unknown = m.clone();
    unknown.sources[0].size_m = None;
    let mut field = Field::new(&f, DRY);
    field.place(&unknown, DVec3::ZERO, DQuat::IDENTITY, one).unwrap();
    assert_eq!(field.pressures(&[DVec3::new(10.0, 0.0, 0.0)])[0].far_field_up_to_hz, None);
}

#[test]
fn a_grid_too_coarse_says_so() {
    // Position inconnue du moteur : la phase qu'elle laisse dans le ballon trahit la grille.
    let f = thirds(-10, 13);
    let ideal = Ideal { position: DVec3::new(0.0, 0.425, 0.0), radius_m: 0.0 };
    let values = ideal.record(&Grid::full(10.0), 8.0, &f, &DRY);
    let coarse = |position| source(ideal, Grid::full(10.0), Symmetry::None, 8.0, &f, DRY, &values, position).balloon.too_coarse_from_hz;
    assert_eq!(coarse(ideal.position), None);
    let from = coarse(DVec3::ZERO).unwrap();
    assert!((300.0..1700.0).contains(&from), "{from}");

    // Des lobes trop fins, sans aucune rotation de phase.
    let piston = Ideal { position: DVec3::ZERO, radius_m: 0.15 };
    let from = |step| measured(piston, Grid::full(step), 8.0, &f, DRY).balloon.too_coarse_from_hz;
    assert!((2000.0..6000.0).contains(&from(10.0).unwrap()), "{:?}", from(10.0));
    assert!(from(5.0).unwrap() > from(10.0).unwrap());
    // 20 kHz, 30 cm : même 2° ne suffisent plus.
    assert_eq!(from(2.0), Some(f[f.len() - 1]));
    assert_eq!(from(1.0), None);
}
