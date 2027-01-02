#![allow(dead_code)]

use glam::DVec3;
use grappe_wave::{solve, Engine, Problem, Skin, Source, Waves};
use num_complex::Complex64;
use std::f64::consts::TAU;

pub const C: f64 = 343.0;
pub const RHO: f64 = 1.2;
pub const LINES: [f64; 8] = [28.7, 40.0, 55.0, 80.0, 100.0, 125.0, 150.0, 175.0];

pub fn db(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

pub fn even(admittance: f64) -> Skin<'static> {
    Skin { admittance: Box::new(move |_| admittance.into()), mass_kg_m2: None }
}

pub fn hard() -> Skin<'static> {
    even(0.0)
}

/// Une source qui joue pareil partout, à toutes les fréquences.
pub fn round(name: &str, at: DVec3) -> Source<'static> {
    Source { name: name.into(), at, plays: Box::new(|_| [1.0.into(), 0.0.into(), 0.0.into(), 0.0.into()]) }
}

pub fn free(sources: Vec<Source>, points: Vec<DVec3>) -> Problem {
    Problem { speed_m_s: C, air_density: RHO, skins: Vec::new(), ground: None, meshes: Vec::new(), sources, points, patches: Vec::new(), lines_hz: LINES.to_vec(), tops_hz: vec![176.0], fine_nodes: 0 }
}

pub fn wave(from: DVec3, to: DVec3, f: f64) -> Complex64 {
    let r = (to - from).length();
    Complex64::from_polar(1.0 / r, -TAU * f * r / C)
}

pub fn block(low: DVec3, high: DVec3) -> Vec<[DVec3; 3]> {
    let p: Vec<DVec3> = (0..8).map(|i| DVec3::new([low.x, high.x][i & 1], [low.y, high.y][i >> 1 & 1], [low.z, high.z][i >> 2])).collect();
    let quads = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
    quads.iter().flat_map(|[a, b, c, d]| [[p[*a], p[*b], p[*c]], [p[*a], p[*c], p[*d]]]).collect()
}

pub fn try_run(p: &Problem) -> Result<Waves, String> {
    solve(p, Engine::Cpu, &|| true)
}

pub fn run(p: &Problem) -> Waves {
    try_run(p).unwrap()
}
