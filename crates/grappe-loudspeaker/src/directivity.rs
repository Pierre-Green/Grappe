//! Ce qu'on dessine d'un relevé : la surface du ballon, les deux coupes
//! principales et l'ouverture par bande.
//!
//! La géométrie ne dépend que des positions : l'interface la reçoit une fois, puis
//! change de fréquence en relisant un tableau de niveaux.

use super::set::Levels;
use super::{Mic, MicAngles, Symmetry};
use glam::DVec3;
use serde::Serialize;
use std::collections::HashMap;

/// Deux positions plus proches que ça sont la même, degrés.
const TOLERANCE_DEG: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Plane {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CutPoint {
    /// Positif à gauche ou en haut.
    pub angle_deg: f64,
    /// Position dans le relevé.
    pub index: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cut {
    pub plane: Plane,
    /// Angles croissants, −180 à 180.
    pub points: Vec<CutPoint>,
    /// Ouverture totale à −6 dB, une par bande ; `None` si elle n'est pas
    /// atteinte des deux côtés.
    pub coverage_deg: Vec<Option<f64>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Directivity {
    pub mics: Vec<Mic>,
    /// Les mêmes, en horizontal et vertical.
    pub angles: Vec<MicAngles>,
    /// Vue de l'origine : avant, gauche, haut. Longueur 1.
    pub directions: Vec<DVec3>,
    /// Triplets d'indices de positions. Vide si elles ne forment pas une grille.
    pub triangles: Vec<u32>,
    /// La position la plus proche de l'axe.
    pub on_axis: usize,
    /// Plus fort niveau de chaque bande, dB.
    pub peak_db: Vec<f32>,
    pub cuts: Vec<Cut>,
}

/// Les angles distincts, croissants.
pub(super) fn distinct(values: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut v: Vec<f64> = values.collect();
    v.sort_by(f64::total_cmp);
    v.dedup_by(|b, a| *b - *a < TOLERANCE_DEG);
    v
}

/// Entre deux roulis plus écartés, on ne sait rien : une coupe seule n'est pas un
/// ballon.
const WIDEST_ROLL_GAP_DEG: f64 = 90.0;

fn find(sorted: &[f64], v: f64) -> usize {
    sorted.partition_point(|x| *x <= v + TOLERANCE_DEG / 2.0).saturating_sub(1)
}

impl Symmetry {
    /// Les roulis où l'on retrouve une position mesurée à ce roulis.
    fn copies(self, roll: f64) -> Vec<f64> {
        let (left_right, top_bottom) = (180.0 - roll, -roll);
        let all = match self {
            Symmetry::None => vec![roll],
            Symmetry::LeftRight => vec![roll, left_right],
            Symmetry::TopBottom => vec![roll, top_bottom],
            Symmetry::Quarter => vec![roll, left_right, top_bottom, roll + 180.0],
        };
        all.into_iter().map(|r| r.rem_euclid(360.0)).collect()
    }
}

fn is_pole(m: &Mic) -> bool {
    m.plateau_deg < TOLERANCE_DEG || m.plateau_deg > 180.0 - TOLERANCE_DEG
}

/// Une grille : une ligne et une colonne par position.
struct Grid {
    rows: Vec<f64>,
    columns: Vec<f64>,
    /// Une ligne réduite à un point : toutes les colonnes y sont la même place.
    poles: Vec<bool>,
}

impl Grid {
    fn polar(mics: &[Mic]) -> Self {
        Self {
            rows: mics.iter().map(|m| m.plateau_deg).collect(),
            columns: mics.iter().map(|m| m.roll_deg).collect(),
            poles: mics.iter().map(is_pole).collect(),
        }
    }

    fn level(angles: &[MicAngles]) -> Self {
        Self {
            rows: angles.iter().map(|a| 90.0 - a.vertical_deg).collect(),
            columns: angles.iter().map(|a| a.horizontal_deg + 180.0).collect(),
            poles: angles.iter().map(|a| a.vertical_deg.abs() > 90.0 - TOLERANCE_DEG).collect(),
        }
    }

    /// Angles distincts, ou `None` si moins de la moitié des cases sont prises.
    fn axes(&self) -> Option<(Vec<f64>, Vec<f64>)> {
        let rows = distinct(self.rows.iter().copied());
        let columns = distinct(self.columns.iter().copied());
        (rows.len() * columns.len() <= 2 * self.rows.len() + 4).then_some((rows, columns))
    }

    fn triangles(&self) -> Vec<u32> {
        let Some((rows, columns)) = self.axes().filter(|(r, c)| r.len() > 1 && c.len() > 1) else {
            return Vec::new();
        };
        let mut cells: HashMap<(usize, usize), u32> = HashMap::new();
        for i in 0..self.rows.len() {
            let r = find(&rows, self.rows[i]);
            cells.entry((r, find(&columns, self.columns[i]))).or_insert(i as u32);
            if self.poles[i] {
                (0..columns.len()).for_each(|c| {
                    cells.entry((r, c)).or_insert(i as u32);
                });
            }
        }
        // Un tour complet se referme ; un relevé partiel garde son trou.
        let widest = columns.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        let closes = columns[0] + 360.0 - columns[columns.len() - 1] <= widest + TOLERANCE_DEG;
        let sides = if closes { columns.len() } else { columns.len() - 1 };
        let mut out = Vec::new();
        for r in 0..rows.len() - 1 {
            for c in 0..sides {
                let next = (c + 1) % columns.len();
                if (columns[next] - columns[c]).rem_euclid(360.0) > WIDEST_ROLL_GAP_DEG + TOLERANCE_DEG {
                    continue;
                }
                let corner = |r, c| cells.get(&(r, c)).copied();
                let corners = (corner(r, c), corner(r + 1, c), corner(r + 1, next), corner(r, next));
                if let (Some(a), Some(b), Some(c), Some(d)) = corners {
                    out.extend([a, b, c, a, c, d]);
                }
            }
        }
        out
    }
}

/// Faux pour une grille faite en horizontal et vertical : ses positions ne
/// tombent pas sur des rayons partant de l'axe.
pub fn follows_rays(mics: &[Mic]) -> bool {
    Grid::polar(mics).axes().is_some()
}

fn triangles(mics: &[Mic], angles: &[MicAngles]) -> Vec<u32> {
    let polar = Grid::polar(mics).triangles();
    if polar.is_empty() { Grid::level(angles).triangles() } else { polar }
}

fn cut(plane: Plane, mics: &[Mic], symmetry: Symmetry) -> Vec<CutPoint> {
    let (positive, negative) = match plane {
        Plane::Horizontal => (0.0, 180.0),
        Plane::Vertical => (90.0, 270.0),
    };
    let mut points = Vec::new();
    for (index, m) in mics.iter().enumerate() {
        for roll in symmetry.copies(m.roll_deg) {
            let near = |to: f64| {
                let d = (roll - to).rem_euclid(360.0);
                d.min(360.0 - d) < TOLERANCE_DEG
            };
            if near(positive) || is_pole(m) {
                points.push(CutPoint { angle_deg: m.plateau_deg, index });
            }
            if near(negative) || (is_pole(m) && m.plateau_deg > 90.0) {
                points.push(CutPoint { angle_deg: -m.plateau_deg, index });
            }
        }
    }
    // Le point derrière ferme un côté mesuré ; seul, il ferait croire à ce côté.
    for side in [-1.0, 1.0] {
        let own = |p: &CutPoint| p.angle_deg * side > TOLERANCE_DEG;
        if !points.iter().any(|p| own(p) && !is_pole(&mics[p.index])) {
            points.retain(|p| !own(p));
        }
    }
    // Tri stable : au même angle, la première position mesurée compte.
    points.sort_by(|a, b| a.angle_deg.total_cmp(&b.angle_deg));
    points.dedup_by(|b, a| b.angle_deg - a.angle_deg < TOLERANCE_DEG);
    points
}

/// Premier passage sous −6 dB de chaque côté de l'axe.
fn coverage(points: &[CutPoint], db: &[f32]) -> Option<f64> {
    let zero = points.iter().position(|p| p.angle_deg.abs() < TOLERANCE_DEG)?;
    let level = |p: &CutPoint| f64::from(db[p.index] - db[points[zero].index]);
    let edge = |side: &mut dyn Iterator<Item = &CutPoint>| {
        let mut last = &points[zero];
        for p in side {
            let (a, b) = (level(last), level(p));
            if b < -6.0 {
                return Some((last.angle_deg + (a + 6.0) / (a - b) * (p.angle_deg - last.angle_deg)).abs());
            }
            last = p;
        }
        None
    };
    Some(edge(&mut points[zero + 1..].iter())? + edge(&mut points[..zero].iter().rev())?)
}

pub fn directivity(mics: Vec<Mic>, levels: &Levels, symmetry: Symmetry) -> Directivity {
    let bands = 0..levels.frequencies_hz.len();
    let cuts = [Plane::Horizontal, Plane::Vertical]
        .into_iter()
        .map(|plane| (plane, cut(plane, &mics, symmetry)))
        .filter(|(_, points)| points.len() >= 3)
        .map(|(plane, points)| {
            let coverage_deg = bands.clone().map(|b| coverage(&points, levels.band(b))).collect();
            Cut { plane, points, coverage_deg }
        })
        .collect();
    let angles: Vec<MicAngles> = mics.iter().map(Mic::angles).collect();
    let by_angle = |a: &usize, b: &usize| mics[*a].plateau_deg.total_cmp(&mics[*b].plateau_deg);
    Directivity {
        directions: mics.iter().map(Mic::direction).collect(),
        triangles: triangles(&mics, &angles),
        on_axis: (0..mics.len()).min_by(by_angle).unwrap_or(0),
        peak_db: bands.map(|b| levels.band(b).iter().copied().fold(f32::NEG_INFINITY, f32::max)).collect(),
        cuts,
        angles,
        mics,
    }
}
