//! Un ballon : la pression autour d'une source, par direction et par fréquence.
//!
//! Un relevé tourne autour d'un centre de rotation, pas du haut-parleur. On le ramène
//! donc d'abord à la position de la source, en tenant compte de la distance réelle du
//! micro : la phase ne varie alors presque plus d'une direction à l'autre, et
//! l'interpolation a un sens. La parallaxe est traitée à la lecture : pour une
//! direction vue de la source, on cherche le point de la sphère de mesure qu'elle perce.

use super::Complex;
use glam::DVec3;
use num_complex::Complex32;
use std::f64::consts::{PI, TAU};

/// Grille régulière, en degrés. Le roulis varie le plus vite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub polar_start: f64,
    pub polar_step: f64,
    pub polar_count: usize,
    pub roll_start: f64,
    pub roll_step: f64,
    pub roll_count: usize,
}

impl Grid {
    /// Toute la sphère.
    pub fn full(step_deg: f64) -> Self {
        let n = (180.0 / step_deg).round() as usize;
        Self { polar_start: 0.0, polar_step: step_deg, polar_count: n + 1, roll_start: 0.0, roll_step: step_deg, roll_count: 2 * n }
    }
    pub fn directions(&self) -> impl Iterator<Item = DVec3> + '_ {
        (0..self.polar_count).flat_map(move |p| {
            (0..self.roll_count).map(move |r| {
                direction(self.polar_start + p as f64 * self.polar_step, self.roll_start + r as f64 * self.roll_step)
            })
        })
    }
}

/// Direction, repère de la source, d'après ses deux angles en degrés.
pub fn direction(polar_deg: f64, roll_deg: f64) -> DVec3 {
    let (sp, cp) = polar_deg.to_radians().sin_cos();
    let (sr, cr) = roll_deg.to_radians().sin_cos();
    DVec3::new(cp, sp * cr, sp * sr)
}

/// Ce qu'on a le droit de recopier là où rien n'est mesuré.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symmetry {
    None,
    LeftRight,
    TopBottom,
    Quarter,
    Axial,
}

impl Symmetry {
    /// Roulis équivalents, degrés.
    fn images(self, roll: f64) -> Vec<f64> {
        match self {
            Symmetry::None | Symmetry::Axial => vec![roll],
            Symmetry::LeftRight => vec![roll, 180.0 - roll],
            Symmetry::TopBottom => vec![roll, -roll],
            Symmetry::Quarter => vec![roll, 180.0 - roll, -roll, 180.0 + roll],
        }
    }
}

/// Où et comment le ballon a été relevé, dans le repère de la source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Capture {
    /// Micro à `distance_m` du centre de rotation, lui-même en `center` vu de la source.
    Sphere { center: DVec3, distance_m: f64, removed_delay_s: f64 },
    /// Ramené à l'infini par une simulation, phase prise au centre de rotation.
    FarField { center: DVec3 },
}

/// Un relevé brut : `values[direction][fréquence]`, NaN là où rien n'est mesuré.
pub struct Raw<'a> {
    pub grid: Grid,
    pub symmetry: Symmetry,
    pub capture: Capture,
    /// Célérité pendant la mesure, m/s.
    pub speed: f64,
    pub frequencies: &'a [f64],
    /// Absorption de l'air pendant la mesure, dB/m, par fréquence. Elle est retirée.
    pub absorption: &'a [f64],
    pub values: &'a [[f32; 2]],
}

/// Une ligne du tableau, ou rien : direction non mesurée.
const MISSING: u32 = u32::MAX;

/// Ballon ramené à sa source, aux fréquences du calcul.
#[derive(Clone, Debug)]
pub struct Balloon {
    grid: Grid,
    capture: Capture,
    /// Nombre de roulis sur le tour complet, et ligne de chaque couple (polaire, roulis).
    rolls: usize,
    rows: Vec<u32>,
    /// Pa·m/V, `[ligne][fréquence]`.
    values: Vec<Complex32>,
    /// Fréquences du calcul que couvre le relevé.
    pub covered: Vec<bool>,
    /// Première fréquence où la grille est trop large : lobes trop fins, ou phase qui tourne
    /// trop vite entre deux directions.
    pub too_coarse_from_hz: Option<f64>,
}

/// Quatre points voisins et leurs poids : polynôme de Lagrange de degré 3.
fn cubic(t: f64) -> [f64; 4] {
    [
        -t * (t - 1.0) * (t - 2.0) / 6.0,
        (t + 1.0) * (t - 1.0) * (t - 2.0) / 2.0,
        -(t + 1.0) * t * (t - 2.0) / 2.0,
        (t + 1.0) * t * (t - 1.0) / 6.0,
    ]
}

/// Les points de grille d'une direction et leurs poids. Vide : direction non mesurée.
#[derive(Default)]
pub struct Stencil {
    at: [(u32, f32); 16],
    len: usize,
}

impl Balloon {
    /// `frequencies` : celles du calcul.
    pub fn new(raw: &Raw, frequencies: &[f64]) -> Result<Self, String> {
        let grid = raw.grid;
        let count = raw.frequencies.len();
        if raw.values.len() != grid.polar_count * grid.roll_count * count || raw.absorption.len() != count {
            return Err("ballon : dimensions incohérentes".into());
        }
        if !raw.frequencies.windows(2).all(|w| w[0] < w[1]) {
            return Err("ballon : fréquences non croissantes".into());
        }
        let turn = 360.0 / grid.roll_step;
        let rolls = turn.round() as usize;
        let axial = raw.symmetry == Symmetry::Axial;
        if !axial && (turn - rolls as f64).abs() > 1e-6 {
            return Err("ballon : le pas de roulis ne divise pas un tour".into());
        }
        if let Capture::Sphere { center, distance_m, .. } = raw.capture {
            if center.length() >= distance_m {
                return Err("ballon : la source est hors de la sphère de mesure".into());
            }
        }

        // Une ligne entière à NaN est une direction non mesurée ; un NaN isolé est un défaut.
        let mut missing = vec![false; grid.polar_count * grid.roll_count];
        for (row, line) in raw.values.chunks_exact(count).enumerate() {
            let bad = line.iter().filter(|v| !v[0].is_finite() || !v[1].is_finite()).count();
            if bad != 0 && bad != count {
                return Err(format!("ballon : la direction {row} n'est mesurée qu'en partie"));
            }
            missing[row] = bad != 0;
        }

        let rolls = if axial { 1 } else { rolls };
        let find = |p: usize, turned: usize| {
            let roll = grid.roll_start + turned as f64 * grid.roll_step;
            let images = if axial { vec![grid.roll_start] } else { raw.symmetry.images(roll) };
            let row = images.into_iter().find_map(|image| {
                let index = (image - grid.roll_start).rem_euclid(360.0) / grid.roll_step;
                let nearest = index.round();
                // Presque un tour : le même point que zéro.
                let r = if !axial && nearest as usize == rolls { 0 } else { nearest as usize };
                let row = p * grid.roll_count + r;
                ((index - nearest).abs() < 1e-6 && r < grid.roll_count && !missing[row]).then_some(row as u32)
            });
            row.unwrap_or(MISSING)
        };
        let rows = (0..grid.polar_count).flat_map(|p| (0..rolls).map(move |r| (p, r))).map(|(p, r)| find(p, r)).collect();

        let covered: Vec<bool> = frequencies
            .iter()
            .map(|f| count > 0 && *f >= raw.frequencies[0] * (1.0 - 1e-9) && *f <= raw.frequencies[count - 1] * (1.0 + 1e-9))
            .collect();
        let mut values = Vec::with_capacity(missing.len() * frequencies.len());
        for (d, line) in grid.directions().zip(raw.values.chunks_exact(count)) {
            let referred: Vec<Complex> = line.iter().enumerate().map(|(i, v)| refer(raw, d, i, *v)).collect();
            values.extend(frequencies.iter().zip(&covered).map(|(f, ok)| {
                let v = if *ok { at_frequency(raw.frequencies, &referred, *f) } else { Complex::ZERO };
                Complex32::new(v.re as f32, v.im as f32)
            }));
        }
        let mut out = Self { grid, capture: raw.capture, rolls, rows, values, covered, too_coarse_from_hz: None };
        out.too_coarse_from_hz = out.coarse(frequencies);
        Ok(out)
    }

    /// La grille est-elle assez serrée ? On devine chaque point mesuré d'après ses voisins,
    /// un pas sur deux : l'écart, à l'ordre 4, vaut seize fois celui du vrai pas. Au-delà
    /// de 1 % du maximum (0,1 dB au plus fort, 1 dB à −20 dB), on prévient.
    fn coarse(&self, frequencies: &[f64]) -> Option<f64> {
        const ACCEPTED: f32 = 0.01;
        let n = frequencies.len();
        let line = |row: u32| &self.values[row as usize * n..][..n];
        let (mut loudest, mut gap) = (vec![0f32; n], vec![0f32; n]);
        for p in 0..self.grid.polar_count as i64 {
            for r in 0..self.rolls as i64 {
                let here = self.row(p, r);
                if here == MISSING {
                    continue;
                }
                loudest.iter_mut().zip(line(here)).for_each(|(l, v)| *l = l.max(v.norm()));
                let along_polar = [-3, -1, 1, 3].map(|i| self.row(p + i, r));
                // Moins de huit roulis : un pas sur deux ne dit plus rien du vrai pas.
                let along_roll = if self.rolls < 8 { [MISSING; 4] } else { [-3, -1, 1, 3].map(|i| self.row(p, r + i)) };
                for around in [along_polar, along_roll] {
                    if around.contains(&MISSING) {
                        continue;
                    }
                    let [a, b, c, d] = around.map(line);
                    for i in 0..n {
                        let guess = (b[i] + c[i]) * 0.5625 - (a[i] + d[i]) * 0.0625;
                        gap[i] = gap[i].max((line(here)[i] - guess).norm() / 16.0);
                    }
                }
            }
        }
        (0..n).find(|&i| gap[i] > ACCEPTED * loudest[i]).map(|i| frequencies[i])
    }

    /// Ligne à un indice qui peut déborder d'un pôle ou d'un tour.
    fn row(&self, polar: i64, roll: i64) -> u32 {
        let g = &self.grid;
        let (last, half) = (g.polar_count as i64 - 1, self.rolls as i64 / 2);
        let crosses = self.rolls == 1 || self.rolls % 2 == 0;
        let end = g.polar_start + last as f64 * g.polar_step;
        // De l'autre côté d'un pôle, le roulis a fait un demi-tour.
        let (polar, roll) = if polar < 0 && g.polar_start == 0.0 && crosses {
            (-polar, roll + half)
        } else if polar > last && (end - 180.0).abs() < 1e-9 && crosses {
            (2 * last - polar, roll + half)
        } else {
            (polar, roll)
        };
        if !(0..=last).contains(&polar) {
            return MISSING;
        }
        self.rows[polar as usize * self.rolls + roll.rem_euclid(self.rolls as i64) as usize]
    }

    /// Les points à combiner pour une direction vue de la source (unitaire, repère de la
    /// source).
    pub fn stencil(&self, towards: DVec3) -> Stencil {
        let seen = match self.capture {
            Capture::FarField { .. } => towards,
            Capture::Sphere { center, distance_m, .. } => {
                let along = towards.dot(center);
                let reach = along + (along * along - center.length_squared() + distance_m * distance_m).sqrt();
                (towards * reach - center) / distance_m
            }
        };
        let g = &self.grid;
        let polar = (seen.y.hypot(seen.z).atan2(seen.x).to_degrees() - g.polar_start) / g.polar_step;
        let roll = (seen.z.atan2(seen.y).to_degrees() - g.roll_start).rem_euclid(360.0) / g.roll_step;
        let last = g.polar_count as f64 - 1.0;
        if polar < -1e-9 || polar > last + 1e-9 {
            return Stencil::default();
        }
        let split = |v: f64| (v.floor() as i64, v - v.floor());
        let (p, tp) = split(polar.clamp(0.0, last));
        let (r, tr) = if self.rolls == 1 { (0, 0.0) } else { split(roll) };
        self.combine(p, cubic(tp), r, cubic(tr))
            // Au bord d'un relevé partiel : entre les seuls voisins immédiats.
            .or_else(|| self.combine(p, [0.0, 1.0 - tp, tp, 0.0], r, [0.0, 1.0 - tr, tr, 0.0]))
            .unwrap_or_default()
    }

    fn combine(&self, p: i64, wp: [f64; 4], r: i64, wr: [f64; 4]) -> Option<Stencil> {
        let mut out = Stencil::default();
        for (i, a) in wp.iter().enumerate() {
            for (j, b) in wr.iter().enumerate() {
                let w = a * b;
                if w.abs() < 1e-12 {
                    continue;
                }
                let row = self.row(p + i as i64 - 1, r + j as i64 - 1);
                if row == MISSING {
                    return None;
                }
                out.at[out.len] = (row, w as f32);
                out.len += 1;
            }
        }
        Some(out)
    }

    /// La réponse à une seule des fréquences du calcul, Pa·m/V.
    pub fn at(&self, stencil: &Stencil, i: usize) -> Complex {
        let n = self.covered.len();
        let sum: Complex32 = stencil.at[..stencil.len].iter().map(|&(row, w)| self.values[row as usize * n + i] * w).sum();
        Complex::new(sum.re.into(), sum.im.into())
    }

    /// La même, à cette fréquence et à la suivante, en une seule lecture.
    pub fn at_pair(&self, stencil: &Stencil, i: usize) -> [Complex; 2] {
        let n = self.covered.len();
        let mut sum = [Complex32::ZERO; 2];
        for &(row, w) in &stencil.at[..stencil.len] {
            let line = &self.values[row as usize * n + i..][..2];
            sum[0] += line[0] * w;
            sum[1] += line[1] * w;
        }
        sum.map(|s| Complex::new(s.re.into(), s.im.into()))
    }

    /// Toutes les directions sont mesurées, ou recopiées par symétrie.
    pub fn is_whole(&self) -> bool {
        let g = &self.grid;
        let end = g.polar_start + (g.polar_count as f64 - 1.0) * g.polar_step;
        g.polar_start == 0.0 && end >= 180.0 - 1e-9 && !self.rows.contains(&MISSING)
    }

    /// Écrit dans `out` la réponse à toutes les fréquences, Pa·m/V.
    pub fn read(&self, stencil: &Stencil, out: &mut [Complex32]) {
        out.fill(Complex32::ZERO);
        let n = out.len();
        for &(row, w) in &stencil.at[..stencil.len] {
            let line = &self.values[row as usize * n..][..n];
            out.iter_mut().zip(line).for_each(|(o, v)| *o += v * w);
        }
    }
}

impl Stencil {
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// Ramène une valeur brute à la source : `S = B · R/r · e^(j(kR − ωτ))`, R étant la
/// distance réelle du micro à la source.
fn refer(raw: &Raw, d: DVec3, i: usize, v: [f32; 2]) -> Complex {
    let w = TAU * raw.frequencies[i];
    let (gain, phase) = match raw.capture {
        Capture::FarField { center } => (1.0, w / raw.speed * d.dot(center)),
        Capture::Sphere { center, distance_m, removed_delay_s } => {
            let range = (center + d * distance_m).length();
            (range / distance_m * 10f64.powf(raw.absorption[i] * range / 20.0), w * (range / raw.speed - removed_delay_s))
        }
    };
    Complex::new(v[0] as f64, v[1] as f64) * Complex::from_polar(gain, phase)
}

/// Entre deux fréquences : amplitude et phase, par le plus court chemin.
pub(crate) fn at_frequency(frequencies: &[f64], values: &[Complex], f: f64) -> Complex {
    let i = frequencies.partition_point(|x| *x < f).clamp(1, frequencies.len().max(2) - 1);
    if frequencies.len() == 1 {
        return values[0];
    }
    let (a, b) = (values[i - 1], values[i]);
    let t = ((f - frequencies[i - 1]) / (frequencies[i] - frequencies[i - 1])).clamp(0.0, 1.0);
    let turn = (b * a.conj()).arg();
    debug_assert!(turn.abs() <= PI || turn.is_nan());
    Complex::from_polar(a.norm() * (1.0 - t) + b.norm() * t, a.arg() + turn * t)
}
