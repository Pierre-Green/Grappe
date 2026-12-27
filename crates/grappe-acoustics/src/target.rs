//! Cibles : l'équilibre tonal voulu, selon le style et le niveau d'écoute.
//!
//! Un **groupe** (« Techno ») rassemble plusieurs courbes, une par niveau : on
//! ne veut pas le même équilibre à 90 et à 105 dB(A). Entre deux niveaux, la
//! courbe est interpolée ; au-delà, la plus proche est gardée et glisse d'un
//! bloc.
//!
//! **Déclinaison dans le public.** Les subs ne se filtrent pas en distance : leur
//! niveau baisse d'une quantité connue par doublement (6 dB en champ libre).
//! C'est donc lui qui commande. En chaque point, on cherche le niveau d'écoute
//! dont la courbe donne exactement ce niveau de subs, et cette courbe devient la
//! cible du point. Devant, c'est naturellement une cible plus forte. Une surface
//! peut aussi imposer ses propres niveaux.
//!
//! Cette déclinaison est une **tolérance**, un `Corridor` : le niveau peut aller du
//! même partout jusqu'à la cible. L'avant peut être plus fort, pas plus que la cible ne
//! le dit, et on ne bride pas les boîtes qui portent loin pour qu'il le soit.

use super::scene::{PlacedSystem, SceneTarget, SoundScene, Surface};
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// Tiers d'octave (nominaux) sur lesquels le niveau en dB(A) est sommé.
const LOUDNESS_BANDS_HZ: [f64; 29] = [
    25.0, 31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0,
    630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0, 8000.0,
    10_000.0, 12_500.0, 16_000.0,
];
/// Bandes des subs, celles qui ancrent la déclinaison.
const SUB_BANDS_HZ: [f64; 4] = [40.0, 50.0, 63.0, 80.0];

/// Niveaux d'écoute explorés autour de la référence, dB, et leur pas.
const SPAN_DB: f64 = 60.0;
const STEP_DB: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetPoint {
    pub frequency_hz: f64,
    pub gain_db: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetCurve {
    /// Niveau d'écoute pour lequel la courbe est faite, dB(A).
    pub level_dba: f64,
    /// Forme par tiers d'octave, dB. Seuls les écarts comptent : le niveau
    /// absolu vient de `level_dba`.
    pub points: Vec<TargetPoint>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetGroup {
    pub id: String,
    pub name: String,
    /// Dans n'importe quel ordre de niveau.
    pub curves: Vec<TargetCurve>,
}

/// Pondération A, dB (CEI 61672-1).
fn a_weighting_db(f: f64) -> f64 {
    let f2 = f * f;
    let r = 12_194f64.powi(2) * f2 * f2
        / ((f2 + 20.6f64.powi(2))
            * ((f2 + 107.7f64.powi(2)) * (f2 + 737.9f64.powi(2))).sqrt()
            * (f2 + 12_194f64.powi(2)));
    20.0 * r.log10() + 2.0
}

impl TargetCurve {
    /// Interpolation en log-fréquence, palier au-delà des extrêmes.
    fn gain_db(&self, f: f64) -> f64 {
        let p = &self.points;
        let i = p.partition_point(|q| q.frequency_hz < f);
        if i == 0 {
            return p[0].gain_db;
        }
        if i == p.len() {
            return p[i - 1].gain_db;
        }
        let (a, b) = (p[i - 1], p[i]);
        let t = (f / a.frequency_hz).ln() / (b.frequency_hz / a.frequency_hz).ln();
        a.gain_db + (b.gain_db - a.gain_db) * t
    }
}

impl TargetGroup {
    pub fn check(&self) -> Result<(), String> {
        let curve = |c: &TargetCurve| {
            (30.0..=140.0).contains(&c.level_dba)
                && c.points.len() >= 2
                && c.points.iter().all(|p| p.frequency_hz > 0.0 && p.gain_db.abs() <= 60.0)
                && c.points.windows(2).all(|w| w[0].frequency_hz < w[1].frequency_hz)
        };
        let mut levels: Vec<f64> = self.curves.iter().map(|c| c.level_dba).collect();
        levels.sort_by(f64::total_cmp);
        let ok = !levels.is_empty()
            && levels.windows(2).all(|w| w[0] < w[1])
            && self.curves.iter().all(curve);
        ok.then_some(()).ok_or_else(|| {
            format!(
                "target « {} » : il faut au moins une courbe, des niveaux tous différents entre 30 et 140 dB(A), et des gains de ±60 dB au plus",
                self.name
            )
        })
    }

    /// Forme de la courbe à ce niveau d'écoute, dB.
    fn shape_db(&self, level: f64, f: f64) -> f64 {
        let below = self.curves.iter().filter(|c| c.level_dba <= level);
        let above = self.curves.iter().filter(|c| c.level_dba >= level);
        let below = below.max_by(|a, b| a.level_dba.total_cmp(&b.level_dba));
        let above = above.min_by(|a, b| a.level_dba.total_cmp(&b.level_dba));
        match (below, above) {
            (Some(a), Some(b)) if a.level_dba < b.level_dba => {
                let t = (level - a.level_dba) / (b.level_dba - a.level_dba);
                a.gain_db(f) + (b.gain_db(f) - a.gain_db(f)) * t
            }
            (Some(c), _) | (None, Some(c)) => c.gain_db(f),
            (None, None) => 0.0,
        }
    }

    /// Niveau en dB(A) de la forme prise telle quelle.
    fn shape_dba(&self, level: f64) -> f64 {
        let energy: f64 = LOUDNESS_BANDS_HZ
            .iter()
            .map(|&f| 10f64.powf((self.shape_db(level, f) + a_weighting_db(f)) / 10.0))
            .sum();
        10.0 * energy.log10()
    }

    /// Niveau voulu dans le tiers d'octave `f`, dB, pour une écoute à `level`.
    pub fn band_level_db(&self, level: f64, f: f64) -> f64 {
        level - self.shape_dba(level) + self.shape_db(level, f)
    }

    /// Niveau voulu des subs, dB.
    fn sub_level_db(&self, level: f64) -> f64 {
        let mean = SUB_BANDS_HZ.iter().map(|&f| self.shape_db(level, f)).sum::<f64>()
            / SUB_BANDS_HZ.len() as f64;
        level - self.shape_dba(level) + mean
    }
}

/// Écarts à la moyenne du public admis en un point, dB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corridor {
    pub low: f64,
    pub high: f64,
}

impl Corridor {
    pub fn exact(db: f64) -> Self {
        Self { low: db, high: db }
    }

    /// Du même niveau partout à la cible, donnée en écart à sa moyenne.
    pub fn up_to(target_db: f64) -> Self {
        Self { low: target_db.min(0.0), high: target_db.max(0.0) }
    }

    /// Distance signée au couloir : nulle dedans.
    pub fn error(&self, relative_db: f64) -> f64 {
        relative_db - relative_db.clamp(self.low, self.high)
    }
}

/// Une cible posée dans une scène : donne le niveau d'écoute visé en un point.
pub struct Aim<'a> {
    pub group: &'a TargetGroup,
    pub settings: SceneTarget,
    /// Positions des subs, au sol : ceux de la scène, posés ou en grappe. Sans
    /// aucun sub, on en suppose au pied de chaque grappe, à défaut sous chaque
    /// enceinte posée.
    subs: Vec<DVec3>,
    /// Niveaux d'écoute au pas `STEP_DB`, et le niveau de subs de chacun
    /// (croissant).
    levels: Vec<f64>,
    sub_levels: Vec<f64>,
}

impl<'a> Aim<'a> {
    /// `None` si la scène n'a pas de cible.
    pub fn new(scene: &SoundScene<'a>) -> Result<Option<Self>, String> {
        let Some(target) = &scene.target else { return Ok(None) };
        let settings = target.settings.clone();
        settings.check()?;
        let group = target.group.ok_or("target introuvable : elle a été supprimée de la bibliothèque")?;
        group.check()?;
        let on_the_ground = |systems: &[PlacedSystem], keep: fn(&PlacedSystem) -> bool| -> Vec<DVec3> {
            systems.iter().filter(|s| s.enabled && keep(s)).map(|s| DVec3::new(s.x, s.y, 0.0)).collect()
        };
        let mut subs = on_the_ground(&scene.cabinets, |s| s.has_subs);
        subs.extend(on_the_ground(&scene.arrays, |s| s.has_subs));
        if subs.is_empty() {
            subs = on_the_ground(&scene.arrays, |_| true);
        }
        if subs.is_empty() {
            subs = on_the_ground(&scene.cabinets, |_| true);
        }
        let count = (2.0 * SPAN_DB / STEP_DB) as usize;
        let levels: Vec<f64> = (0..=count)
            .map(|i| settings.level_dba - SPAN_DB + i as f64 * STEP_DB)
            .collect();
        // Des courbes très différentes pourraient faire baisser les subs quand
        // le niveau monte : on garde l'enveloppe croissante, inversible.
        let mut top = f64::NEG_INFINITY;
        let sub_levels = levels
            .iter()
            .map(|&l| {
                top = top.max(group.sub_level_db(l));
                top
            })
            .collect();
        Ok(Some(Self { group, settings, subs, levels, sub_levels }))
    }

    /// Baisse du niveau des subs entre la distance de référence et `p`, dB.
    /// Les piles de subs s'ajoutent en énergie, ramenées à une seule : loin
    /// d'elles, la distance est celle du centre.
    fn sub_drop_db(&self, p: DVec3) -> f64 {
        let per_doubling = self.settings.drop_per_doubling_db;
        let mean = self
            .subs
            .iter()
            .map(|s| {
                let doublings = (s.distance(p).max(1.0) / self.settings.reference_m).log2();
                10f64.powf(-per_doubling * doublings / 10.0)
            })
            .sum::<f64>()
            / self.subs.len() as f64;
        -10.0 * mean.log10()
    }

    /// Niveau d'écoute visé, dB(A), au point `p` de la surface, à la fraction
    /// `v` de sa longueur.
    pub fn level_at(&self, surface: &Surface, p: DVec3, v: f64) -> Result<f64, String> {
        if let Some([front, rear]) = surface.target_levels_dba {
            return Ok(front + (rear - front) * v);
        }
        if self.subs.is_empty() {
            return Err("target : aucune source active, la baisse avec la distance est inconnue. Active une source ou impose les niveaux des surfaces".into());
        }
        let wanted = self.group.sub_level_db(self.settings.level_dba) - self.sub_drop_db(p);
        let i = self.sub_levels.partition_point(|s| *s < wanted).clamp(1, self.levels.len() - 1);
        let (a, b) = (self.sub_levels[i - 1], self.sub_levels[i]);
        let t = if b > a { ((wanted - a) / (b - a)).clamp(0.0, 1.0) } else { 0.0 };
        Ok(self.levels[i - 1] + t * STEP_DB)
    }

    /// Niveaux visés sur une grille rangée par lignes, de l'avant vers l'arrière.
    pub fn levels_on(&self, s: &Surface, points: &[DVec3], columns: usize) -> Result<Vec<f64>, String> {
        let last = (points.len() / columns - 1) as f64;
        points
            .iter()
            .enumerate()
            .map(|(i, p)| self.level_at(s, *p, (i / columns) as f64 / last))
            .collect()
    }
}
