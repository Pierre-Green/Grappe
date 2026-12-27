//! Le réglage d'une bande : un moindres carrés borné, résolu par
//! Levenberg-Marquardt projeté.

use super::super::field::BandSelection;
use super::super::scene::{PlacedSystem, SoundScene, SurfaceRole};
use super::super::source::{Complex, Radiator};
use super::super::target::Corridor;
use super::sampling::Sampling;
use glam::DVec3;

/// Coûts par dB² : perte de niveau, écart entre voisines, saut entre bandes.
const COST_LEVEL: f64 = 0.01;
const COST_NEIGHBOUR: f64 = 0.03;
const COST_BAND: f64 = 0.02;
/// Poids d'une zone à éviter face au public, et niveau relatif sous lequel on
/// n'y cherche plus rien.
const AVOID_WEIGHT: f64 = 0.1;
const AVOID_FLOOR_DB: f64 = -20.0;
/// Le plafond est visé avec cette marge : la grille et le FIR arrondissent.
const CAP_MARGIN_DB: f64 = 0.7;
pub(super) const CAP_WEIGHTS: [f64; 3] = [10.0, 100.0, 1000.0];

/// Contribution de chaque boîte à chaque point, sur les raies d'une bande. Les grappes s'y
/// somment en énergie, même dans le grave : un filtre commun ne comble pas une interférence.
/// Rangée `[raie][point][boîte]`, boîtes de toutes les grappes à la suite.
pub(super) struct Transfer {
    data: Vec<Complex>,
    points: usize,
    lines: usize,
    pub boxes: usize,
    /// Début et fin de chaque grappe parmi les boîtes.
    arrays: Vec<std::ops::Range<usize>>,
}

impl Transfer {
    pub fn new(points: &[DVec3], active: &[&PlacedSystem], band_hz: f64, scene: &SoundScene) -> Result<Self, String> {
        let speed = scene.atmosphere.speed_of_sound();
        let lines = BandSelection::ThirdOctave { frequency_hz: band_hz }.lines()?;
        let mut arrays = Vec::new();
        let mut boxes = 0;
        for a in active {
            arrays.push(boxes..boxes + a.sources.len());
            boxes += a.sources.len();
        }
        let mut data = Vec::with_capacity(lines.len() * points.len() * boxes);
        for &f in &lines {
            let absorption = scene.atmosphere.absorption_db_per_m(f);
            let radiators: Vec<Radiator> = active
                .iter()
                .flat_map(|a| &a.sources)
                .map(|&s| Radiator::new(s, f, speed, absorption))
                .collect();
            for p in points {
                data.extend(radiators.iter().map(|r| r.pressure(*p)));
            }
        }
        Ok(Self { data, points: points.len(), lines: lines.len(), boxes, arrays })
    }

    /// Niveau (dB) en chaque point pour ces gains, et sa dérivée par boîte si
    /// demandée : `dL/dx_i = Re(S̄·gᵢAᵢ) / E`, avec `S` la somme de la grappe.
    pub fn levels(&self, gains_db: &[f64], mut jacobian: Option<&mut Vec<f64>>) -> Vec<f64> {
        let gains: Vec<f64> = gains_db.iter().map(|g| 10f64.powf(g / 20.0)).collect();
        if let Some(j) = jacobian.as_deref_mut() {
            j.clear();
            j.resize(self.points * self.boxes, 0.0);
        }
        (0..self.points)
            .map(|p| {
                let mut energy = 0.0;
                for l in 0..self.lines {
                    let start = (l * self.points + p) * self.boxes;
                    let row = &self.data[start..start + self.boxes];
                    for array in &self.arrays {
                        let mut sum = Complex::default();
                        for i in array.clone() {
                            sum.re += gains[i] * row[i].re;
                            sum.im += gains[i] * row[i].im;
                        }
                        energy += sum.norm_sqr();
                        if let Some(j) = jacobian.as_deref_mut() {
                            for i in array.clone() {
                                j[p * self.boxes + i] +=
                                    gains[i] * (sum.re * row[i].re + sum.im * row[i].im);
                            }
                        }
                    }
                }
                let energy = energy.max(1e-30);
                if let Some(j) = jacobian.as_deref_mut() {
                    j[p * self.boxes..(p + 1) * self.boxes].iter_mut().for_each(|d| *d /= energy);
                }
                10.0 * (energy / self.lines as f64).log10()
            })
            .collect()
    }
}

/// Le problème d'une bande.
pub(super) struct BandProblem<'a> {
    pub transfer: &'a Transfer,
    pub sampling: &'a Sampling<'a>,
    pub reference: &'a [f64],
    /// Importance de chaque point du public dans l'ajustement.
    pub fit: &'a [f64],
    /// Écarts à la moyenne admis, par point (utile dans le public seulement).
    pub target: &'a [Corridor],
    /// Variable qui pilote chaque boîte : les boîtes d'un même canal d'ampli
    /// partagent la leur. `None` : la boîte n'est pas réglée.
    pub channel: &'a [Option<usize>],
    /// Paires de canaux voisins dans une même grappe.
    pub neighbours: &'a [(usize, usize)],
    pub previous: &'a [f64],
    /// Atténuation maximale dans cette bande, dB (positive).
    pub limit: f64,
    pub cap_weight: f64,
}

/// Système normal accumulé résidu par résidu : `JᵀJ`, `Jᵀr` et le coût.
struct Normal {
    n: usize,
    h: Vec<f64>,
    g: Vec<f64>,
    cost: f64,
}

impl Normal {
    fn add(&mut self, weight: f64, r: f64, row: &[f64]) {
        self.cost += weight * r * r;
        for i in 0..self.n {
            self.g[i] += weight * r * row[i];
            for k in 0..=i {
                self.h[i * self.n + k] += weight * row[i] * row[k];
            }
        }
    }
}

impl BandProblem<'_> {
    fn spread(&self, x: &[f64]) -> Vec<f64> {
        self.channel.iter().map(|c| c.map_or(0.0, |c| x[c])).collect()
    }

    fn evaluate(&self, x: &[f64], with_gradient: bool) -> Normal {
        let n = x.len();
        let boxes = self.transfer.boxes;
        let mut by_box = Vec::new();
        let levels = self.transfer.levels(&self.spread(x), with_gradient.then_some(&mut by_box));
        // Dérivées ramenées aux canaux, relatives à celles de la moyenne.
        let mut rows = vec![0.0; if with_gradient { levels.len() * n } else { 0 }];
        let mut mean_row = vec![0.0; n];
        if with_gradient {
            for p in 0..levels.len() {
                for (b, c) in self.channel.iter().enumerate() {
                    let Some(c) = *c else { continue };
                    let d = by_box[p * boxes + b];
                    rows[p * n + c] += d;
                    mean_row[c] += self.reference[p] * d;
                }
            }
            for row in rows.chunks_mut(n) {
                row.iter_mut().zip(&mean_row).for_each(|(d, m)| *d -= m);
            }
        }
        let mean: f64 = levels.iter().zip(self.reference).map(|(l, w)| l * w).sum();

        let zero = vec![0.0; n];
        let mut out = Normal { n, h: vec![0.0; n * n], g: vec![0.0; n], cost: 0.0 };
        for zone in &self.sampling.zones {
            let s = zone.surface;
            for p in zone.range.clone() {
                let relative = levels[p] - mean;
                let row = if with_gradient { &rows[p * n..(p + 1) * n] } else { &zero[..] };
                if s.role == SurfaceRole::Audience {
                    out.add(self.fit[p], self.target[p].error(relative), row);
                }
                if s.role == SurfaceRole::Avoid && relative > AVOID_FLOOR_DB {
                    let w = AVOID_WEIGHT * self.sampling.weights[p];
                    out.add(w, relative - AVOID_FLOOR_DB, row);
                }
                if let Some(cap) = s.max_relative_db {
                    let over = relative - (cap - CAP_MARGIN_DB);
                    if over > 0.0 {
                        out.add(self.cap_weight * self.sampling.weights[p], over, row);
                    }
                }
            }
        }
        let mut unit = vec![0.0; n];
        for c in 0..n {
            unit[c] = 1.0;
            out.add(COST_LEVEL / n as f64, x[c], &unit);
            out.add(COST_BAND / n as f64, x[c] - self.previous[c], &unit);
            unit[c] = 0.0;
        }
        for &(a, b) in self.neighbours {
            unit[a] = 1.0;
            unit[b] = -1.0;
            out.add(COST_NEIGHBOUR / n as f64, x[a] - x[b], &unit);
            unit[a] = 0.0;
            unit[b] = 0.0;
        }
        out
    }

    /// Levenberg-Marquardt, bornes `[-limit, 0]` par ensemble actif.
    pub fn descend(&self, mut x: Vec<f64>) -> (Vec<f64>, f64) {
        let n = x.len();
        let mut damping = 1e-3;
        let mut state = self.evaluate(&x, true);
        for _ in 0..60 {
            // Une variable contre sa borne, que le gradient y pousse, est figée.
            let free: Vec<usize> = (0..n)
                .filter(|&i| {
                    !(x[i] >= 0.0 && state.g[i] < 0.0 || x[i] <= -self.limit && state.g[i] > 0.0)
                })
                .collect();
            if free.is_empty() {
                break;
            }
            let Some(step) = solve(&state, &free, damping) else {
                damping *= 10.0;
                continue;
            };
            let mut next = x.clone();
            for (&i, d) in free.iter().zip(&step) {
                next[i] = (x[i] - d).clamp(-self.limit, 0.0);
            }
            let moved = next.iter().zip(&x).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            let cost = self.evaluate(&next, false).cost;
            if cost < state.cost {
                let gain = state.cost - cost;
                x = next;
                state = self.evaluate(&x, true);
                damping = (damping * 0.3).max(1e-9);
                if gain < 1e-7 * state.cost || moved < 1e-3 {
                    break;
                }
            } else {
                damping *= 5.0;
                if damping > 1e8 {
                    break;
                }
            }
        }
        let cost = state.cost;
        (x, cost)
    }
}

/// Résout `(H + μ·diag H)·d = g` sur les variables libres, par Cholesky.
fn solve(state: &Normal, free: &[usize], damping: f64) -> Option<Vec<f64>> {
    let m = free.len();
    let h = |a: usize, b: usize| {
        let (i, k) = (free[a].max(free[b]), free[a].min(free[b]));
        state.h[i * state.n + k]
    };
    let mut l = vec![0.0; m * m];
    for i in 0..m {
        for k in 0..=i {
            let dot: f64 = (0..k).map(|j| l[i * m + j] * l[k * m + j]).sum();
            let mut v = h(i, k) - dot;
            if i == k {
                v += damping * h(i, i) + 1e-12;
                if v <= 0.0 {
                    return None;
                }
                l[i * m + i] = v.sqrt();
            } else {
                l[i * m + k] = v / l[k * m + k];
            }
        }
    }
    let mut d: Vec<f64> = free.iter().map(|&i| state.g[i]).collect();
    for i in 0..m {
        let dot: f64 = (0..i).map(|j| l[i * m + j] * d[j]).sum();
        d[i] = (d[i] - dot) / l[i * m + i];
    }
    for i in (0..m).rev() {
        let dot: f64 = (i + 1..m).map(|j| l[j * m + i] * d[j]).sum();
        d[i] = (d[i] - dot) / l[i * m + i];
    }
    Some(d)
}
