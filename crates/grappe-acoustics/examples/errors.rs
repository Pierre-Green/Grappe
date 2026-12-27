//! Erreurs du moteur par tiers d'octave, face à des solutions exactes, puis sa vitesse.
//!
//! ```bash
//! cargo run --release -p grappe-acoustics --example errors
//! ```

use glam::{DQuat, DVec3};
use grappe_acoustics::balloons::balloon::{Capture, Grid, Raw, Symmetry};
use grappe_acoustics::balloons::virtual_mic::Ideal;
use grappe_acoustics::balloons::{Air, Atmosphere, Balloon, Complex, Drive, Field, Loudspeaker, Source};
use std::time::Instant;

const AIR: Air = Air { atmosphere: Atmosphere { temperature_c: 20.0, humidity_pct: 50.0, pressure_kpa: 101.325 }, absorption: true };
/// Distance du banc virtuel, m.
const BENCH_M: f64 = 8.0;

/// Une source dont on connaît la pression partout.
struct Truth {
    position: DVec3,
    size_m: f64,
    parts: Vec<Ideal>,
}

impl Truth {
    fn piston(position: DVec3, radius_m: f64) -> Self {
        Self { position, size_m: 2.0 * radius_m, parts: vec![Ideal { position, radius_m }] }
    }
    /// Un ruban vertical, fait de monopôles serrés.
    fn ribbon(position: DVec3, height: f64) -> Self {
        let n = 96;
        let parts = (0..n).map(|i| position + DVec3::Z * ((i as f64 + 0.5) / n as f64 - 0.5) * height);
        Self { position, size_m: height, parts: parts.map(|position| Ideal { position, radius_m: 0.0 }).collect() }
    }
    fn pressure(&self, point: DVec3, f: f64) -> Complex {
        self.parts.iter().map(|p| p.pressure(point, f, &AIR)).sum::<Complex>() / self.parts.len() as f64
    }
    fn measured(&self, grid: Grid, frequencies: &[f64]) -> Source {
        let mut values = vec![[0f32; 2]; grid.polar_count * grid.roll_count * frequencies.len()];
        for p in &self.parts {
            for (v, add) in values.iter_mut().zip(p.record(&grid, BENCH_M, frequencies, &AIR)) {
                v[0] += add[0] / self.parts.len() as f32;
                v[1] += add[1] / self.parts.len() as f32;
            }
        }
        let absorption: Vec<f64> = frequencies.iter().map(|f| AIR.absorption_db_per_m(*f)).collect();
        let capture = Capture::Sphere { center: -self.position, distance_m: BENCH_M, removed_delay_s: BENCH_M / AIR.speed() };
        let raw = Raw { grid, symmetry: Symmetry::None, capture, speed: AIR.speed(), frequencies, absorption: &absorption, values: &values };
        Source {
            id: "s".into(), input: "in".into(), position: self.position, orientation: DQuat::IDENTITY, polarity: 1.0, band_hz: None,
            size_m: Some(self.size_m), passive: vec![Some(Complex::ONE); frequencies.len()], balloon: Balloon::new(&raw, frequencies).unwrap(),
        }
    }
}

fn boxed(truths: &[Truth], step: f64, frequencies: &[f64]) -> Loudspeaker {
    let sources = truths.iter().map(|t| t.measured(Grid::full(step), frequencies)).collect();
    Loudspeaker { id: "e".into(), variant: None, fingerprint: String::new(), synthetic: true, absolute: true, sources, notes: vec![] }
}

/// Une grappe de `n` boîtes pas à pas de 550 mm, courbée de 2° par boîte.
fn curved(n: usize) -> Vec<(DVec3, DQuat)> {
    let mut at = DVec3::new(0.0, 0.0, 9.0);
    (0..n).map(|i| {
        let turn = DQuat::from_rotation_y((2.0 * i as f64).to_radians());
        let here = at;
        at -= turn * DVec3::Z * 0.55;
        (here, turn)
    }).collect()
}

/// Écart le plus grand par fréquence, dB et degrés, là où le niveau reste à moins de
/// 20 dB du plus fort à la même distance : dans un creux, un écart en dB ne dit rien.
fn worst(truths: &[Truth], speaker: &Loudspeaker, poses: &[(DVec3, DQuat)], points: &[DVec3], frequencies: &[f64]) -> Vec<(f64, f64)> {
    let mut field = Field::new(frequencies, AIR);
    for (p, q) in poses {
        field.place(speaker, *p, *q, |_| Ok(Drive::volts(1.0))).unwrap();
    }
    let found = field.pressures(points);
    frequencies.iter().enumerate().map(|(i, f)| {
        let exact: Vec<Complex> = points.iter().map(|point| {
            poses.iter().map(|(at, turn)| truths.iter().map(|t| t.pressure(turn.inverse() * (point - at), *f)).sum::<Complex>()).sum()
        }).collect();
        let loudest = exact.iter().map(|p| p.norm()).fold(0.0, f64::max);
        found.iter().zip(&exact).filter(|(_, e)| e.norm() > loudest / 10.0).fold((0.0f64, 0.0f64), |w, (r, e)| {
            let ratio = r.pressure[i].unwrap() / e;
            (w.0.max(20.0 * ratio.norm().log10().abs()), w.1.max(ratio.arg().to_degrees().abs()))
        })
    }).collect()
}

fn main() {
    let thirds: Vec<f64> = (-16..=12).map(|i| 1000.0 * 10f64.powf(i as f64 / 10.0)).collect();
    // Devant, jusqu'à 60° de l'axe, hors des angles de la grille.
    let arc = |range: f64| (0..200).map(|i| {
        let (off, roll) = ((i as f64 * 0.618_034).fract() * 60f64.to_radians(), i as f64 * 2.4);
        DVec3::new(off.cos(), off.sin() * roll.cos(), off.sin() * roll.sin()) * range
    }).collect::<Vec<_>>();
    let audience: Vec<DVec3> = (0..200).map(|i| DVec3::new(10.0 + 0.25 * i as f64, (i as f64 * 0.77).sin() * 8.0, 1.7)).collect();

    let pistons = || vec![
        Truth::piston(DVec3::new(0.0, 0.425, 0.0), 0.15),
        Truth::piston(DVec3::new(0.0, -0.425, 0.0), 0.15),
        Truth::piston(DVec3::ZERO, 0.05),
    ];
    let ribbon = || vec![Truth::ribbon(DVec3::ZERO, 0.464)];
    let alone = [(DVec3::ZERO, DQuat::IDENTITY)];
    let case = |truths: Vec<Truth>, step: f64, poses: &[(DVec3, DQuat)], points: &[DVec3]| {
        let speaker = boxed(&truths, step, &thirds);
        let nearest = points.iter().flat_map(|p| poses.iter().map(|(at, _)| (*p - *at).length())).fold(f64::INFINITY, f64::min);
        let lowest = |it: &mut dyn Iterator<Item = Option<f64>>| it.flatten().fold(f64::INFINITY, f64::min);
        let coarse = lowest(&mut speaker.sources.iter().map(|s| s.balloon.too_coarse_from_hz));
        let near = lowest(&mut speaker.sources.iter().map(|s| s.far_field_hz(nearest.min(BENCH_M), AIR.speed())));
        (worst(&truths, &speaker, poses, points, &thirds), coarse, near)
    };
    type Case<'a> = (&'a str, Vec<Truth>, f64, Vec<(DVec3, DQuat)>, Vec<DVec3>);
    let cases: Vec<Case> = vec![
        ("boîte 3 voies, grille 5°, à 30 m", pistons(), 5.0, alone.to_vec(), arc(30.0)),
        ("boîte 3 voies, grille 10°, à 30 m", pistons(), 10.0, alone.to_vec(), arc(30.0)),
        ("12 boîtes courbées, grille 5°, public 10-60 m", pistons(), 5.0, curved(12), audience),
        ("ruban 464 mm, grille 1°, à 8 m", ribbon(), 1.0, alone.to_vec(), arc(8.0)),
        ("ruban 464 mm, grille 5°, à 8 m", ribbon(), 5.0, alone.to_vec(), arc(8.0)),
        ("ruban 464 mm, grille 1°, à 3 m", ribbon(), 1.0, alone.to_vec(), arc(3.0)),
        ("ruban 464 mm, grille 1°, à 50 m", ribbon(), 1.0, alone.to_vec(), arc(50.0)),
    ];
    let columns: Vec<_> = std::thread::scope(|scope| {
        let case = &case;
        let running: Vec<_> = cases.into_iter()
            .map(|(name, truths, step, poses, points)| scope.spawn(move || (name, case(truths, step, &poses, &points)))).collect();
        running.into_iter().map(|r| r.join().unwrap()).collect()
    });
    for (name, (_, coarse, near)) in &columns {
        println!("- {name} : grille trop large dès {coarse:.0} Hz, champ proche dès {near:.0} Hz");
    }
    print!("\n| Hz |");
    columns.iter().for_each(|(name, _)| print!(" {name} |"));
    print!("\n|---|");
    columns.iter().for_each(|_| print!("---|"));
    println!();
    for (i, f) in thirds.iter().enumerate() {
        print!("| {f:.0} |");
        columns.iter().for_each(|(_, e)| print!(" {:.3} dB, {:.2}° |", e.0[i].0, e.0[i].1));
        println!();
    }

    let fine: Vec<f64> = (0..240).map(|i| 20.0 * 2f64.powf(i as f64 / 24.0)).collect();
    let start = Instant::now();
    let speaker = boxed(&pistons(), 5.0, &fine);
    println!("\nPréparation des 3 ballons (relevé virtuel compris) : {:.0} ms", start.elapsed().as_secs_f64() * 1e3);
    let points: Vec<DVec3> = (0..10_000).map(|i| DVec3::new(5.0 + (i / 100) as f64 * 0.5, (i % 100) as f64 * 0.3 - 15.0, 1.7)).collect();
    for _ in 0..3 {
        let start = Instant::now();
        let mut field = Field::new(&fine, AIR);
        for (p, q) in curved(12) {
            field.place(&speaker, p, q, |_| Ok(Drive::volts(1.0))).unwrap();
        }
        let sum: f64 = field.pressures(&points).iter().flat_map(|r| &r.pressure).map(|p| p.unwrap().norm()).sum();
        println!("12 boîtes × 3 sources × 10 000 points × {} fréquences : {:.0} ms (somme {sum:.6})", fine.len(), start.elapsed().as_secs_f64() * 1e3);
    }
}
