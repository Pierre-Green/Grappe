//! Où l'autofilter regarde : les points de chaque surface, leur poids, et ce qui
//! y est visé.

use super::super::predict::weights;
use super::super::scene::{SoundScene, Surface, SurfaceRole};
use super::super::target::{Aim, Corridor};
use glam::DVec3;

/// Points d'une surface pour l'optimiseur ou le bilan.
pub(super) struct Zone<'a> {
    pub surface: &'a Surface,
    /// Indices dans la liste commune de points.
    pub range: std::ops::Range<usize>,
}

pub(super) struct Sampling<'a> {
    pub points: Vec<DVec3>,
    /// Somme à 1 par surface.
    pub weights: Vec<f64>,
    pub zones: Vec<Zone<'a>>,
    /// Niveau d'écoute visé par point, dB(A) ; vide sans cible, 0 hors public.
    pub aimed_dba: Vec<f64>,
}

impl<'a> Sampling<'a> {
    pub fn new(scene: &'a SoundScene, count: f64, aim: Option<&Aim>) -> Result<Self, String> {
        let mut s = Self {
            points: Vec::new(),
            weights: Vec::new(),
            zones: Vec::new(),
            aimed_dba: Vec::new(),
        };
        for surface in scene.surfaces.iter().filter(|s| s.enabled) {
            surface.check()?;
            let width = surface.front_width.max(surface.rear_width);
            let grid = surface.grid((width * surface.length / count).sqrt());
            let w = weights(grid.columns, grid.rows, surface.front_width, surface.rear_width);
            let total: f64 = w.iter().sum();
            let start = s.points.len();
            match aim {
                Some(aim) if surface.role == SurfaceRole::Audience => {
                    s.aimed_dba.extend(aim.levels_on(surface, &grid.points, grid.columns)?);
                }
                Some(_) => s.aimed_dba.extend(vec![0.0; grid.points.len()]),
                None => {}
            }
            s.points.extend(grid.points);
            s.weights.extend(w.iter().map(|w| w / total));
            s.zones.push(Zone { surface, range: start..s.points.len() });
        }
        Ok(s)
    }

    pub fn audience(&self) -> impl Iterator<Item = &Zone<'a>> {
        self.zones.iter().filter(|z| z.surface.role == SurfaceRole::Audience)
    }

    /// Poids de chaque point dans la moyenne du public (0 hors public), par
    /// aire réelle — la même référence que la carte.
    pub fn reference_weights(&self) -> Vec<f64> {
        let area = |z: &Zone| z.surface.length * (z.surface.front_width + z.surface.rear_width);
        let total: f64 = self.audience().map(area).sum();
        let mut w = vec![0.0; self.points.len()];
        for z in self.audience() {
            for i in z.range.clone() {
                w[i] = self.weights[i] * area(z) / total;
            }
        }
        w
    }
}

/// Distance au sol à la source la plus proche (voir `SoundScene::origins`), m.
fn ground_distance(p: DVec3, origins: &[DVec3]) -> f64 {
    origins
        .iter()
        .map(|o| (*o - p).truncate().length())
        .fold(f64::INFINITY, f64::min)
}

/// Autant de poids à chaque doublement de distance. À l'aire seule, les
/// premiers rangs ne compteraient presque pas, et le calcul les sacrifierait
/// pour gagner quelques dixièmes sur le fond.
pub(super) fn fit_weights(sampling: &Sampling, reference: &[f64], origins: &[DVec3]) -> Vec<f64> {
    const NEAREST_M: f64 = 3.0;
    let mut fit: Vec<f64> = sampling
        .points
        .iter()
        .zip(reference)
        .map(|(p, w)| w / ground_distance(*p, origins).max(NEAREST_M))
        .collect();
    let total: f64 = fit.iter().sum();
    fit.iter_mut().for_each(|w| *w /= total);
    fit
}

/// Parts du public, en aire, qui sont le plus près et le plus loin des sources :
/// deux listes de poids de somme 1.
pub(super) fn edge_weights(sampling: &Sampling, reference: &[f64], origins: &[DVec3]) -> [Vec<f64>; 2] {
    const SHARE: f64 = 0.1;
    let mut order: Vec<(f64, usize)> = (0..reference.len())
        .filter(|&i| reference[i] > 0.0)
        .map(|i| (ground_distance(sampling.points[i], origins), i))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let pick = |order: &mut dyn Iterator<Item = &(f64, usize)>| {
        let mut out = vec![0.0; reference.len()];
        let mut sum = 0.0;
        for &(_, i) in order {
            if sum >= SHARE {
                break;
            }
            out[i] = reference[i];
            sum += reference[i];
        }
        out.iter_mut().for_each(|w| *w /= sum);
        out
    };
    [pick(&mut order.iter()), pick(&mut order.iter().rev())]
}

/// Décroissance visée sans cible, dB par doublement de la distance à la source la plus proche.
const PLAIN_SLOPE_DB: f64 = 1.5;

/// Ce qui est visé sans cible : l'écart à la moyenne du public d'une décroissance douce.
pub(super) fn regular(sampling: &Sampling, reference: &[f64], origins: &[DVec3]) -> Vec<f64> {
    let nearest = |p: &DVec3| origins.iter().map(|o| o.distance(*p)).fold(f64::INFINITY, f64::min);
    let raw: Vec<f64> = sampling.points.iter().map(|p| -PLAIN_SLOPE_DB * nearest(p).max(1.0).log2()).collect();
    let mean: f64 = raw.iter().zip(reference).map(|(t, w)| t * w).sum();
    raw.into_iter().map(|t| t - mean).collect()
}

/// Ce qui est admis dans une bande en chaque point, et le niveau moyen visé
/// dans le public, dB absolus (0 sans cible).
pub(super) fn corridors(
    aim: Option<&Aim>,
    sampling: &Sampling,
    reference: &[f64],
    regular: &[f64],
    f: f64,
) -> (Vec<Corridor>, f64) {
    let Some(aim) = aim else {
        return (regular.iter().map(|&r| Corridor::exact(r)).collect(), 0.0);
    };
    let raw: Vec<f64> = sampling
        .aimed_dba
        .iter()
        .zip(reference)
        .map(|(&l, &w)| if w > 0.0 { aim.group.band_level_db(l, f) } else { 0.0 })
        .collect();
    let mean: f64 = raw.iter().zip(reference).map(|(t, w)| t * w).sum();
    (raw.iter().map(|t| Corridor::up_to(t - mean)).collect(), mean)
}
