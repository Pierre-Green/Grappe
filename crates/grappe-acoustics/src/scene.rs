//! Ce que la prédiction reçoit : des enceintes déjà posées, l'air, et les surfaces où
//! lire le niveau. D'où viennent les positions ne la regarde pas.

use std::borrow::Cow;
use super::air::Atmosphere;
use super::matrix::Matrix;
use super::reflection::Reflections;
use super::source::{Balloons, PlacedSource};
use super::target::TargetGroup;
use super::waves::Solid;
use grappe_wave::Waves;
use std::sync::Arc;
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// Comment les sources se calent entre elles. À l'intérieur d'une grappe ou d'un montage de
/// subs, rien ne change : c'est ce qui fait leur directivité.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "SavedPhase")]
pub enum Phase {
    /// Leurs distances, leurs retards et leurs polarités.
    #[default]
    Real,
    /// Idéale de chaque côté : ce qui joue le même canal arrive ensemble et en phase. L'écart
    /// entre la gauche et la droite reste vrai : c'est lui qui place le son.
    Sides,
    /// Toutes arrivent partout ensemble et en phase.
    Ideal,
}

/// Tel qu'enregistré. Un projet d'avant disait seulement s'il était aligné, gauche et droite
/// comprises, ce qui effaçait l'image : il s'ouvre avec un vrai écart entre elles.
#[derive(Deserialize)]
#[serde(untagged)]
enum SavedPhase {
    Aligned(bool),
    Named(PhaseName),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum PhaseName {
    Real,
    Sides,
    Ideal,
}

impl From<SavedPhase> for Phase {
    fn from(saved: SavedPhase) -> Self {
        match saved {
            SavedPhase::Aligned(false) | SavedPhase::Named(PhaseName::Real) => Self::Real,
            SavedPhase::Aligned(true) | SavedPhase::Named(PhaseName::Sides) => Self::Sides,
            SavedPhase::Named(PhaseName::Ideal) => Self::Ideal,
        }
    }
}

/// Une scène prête à calculer. Mètres et degrés, repère de `super`.
pub struct SoundScene<'a> {
    pub name: &'a str,
    pub atmosphere: Atmosphere,
    pub phase: Phase,
    pub surfaces: Cow<'a, [Surface]>,
    pub autofilter: AutofilterSettings,
    pub target: Option<AimedTarget<'a>>,
    /// Le sol et les objets qui renvoient le son. Vide : champ libre.
    pub reflections: Reflections<'a>,
    /// Les mêmes objets, avec toute leur forme : ce que lit le calcul d'ondes.
    pub solids: Vec<Solid<'a>>,
    /// Le grave de cette scène, déjà calculé comme une onde (`waves::compute`).
    pub waves: Option<Arc<Waves>>,
    /// Les grappes : leurs enceintes se somment en complexe.
    pub arrays: Vec<PlacedSystem<'a>>,
    /// Les enceintes posées seules.
    pub cabinets: Vec<PlacedSystem<'a>>,
    /// Modèles qui jouent autrement qu'en omnidirectionnel, ou qui ont des ballons, sans
    /// répétition.
    pub playing: Vec<PlayingModel<'a>>,
    /// Données illisibles ou absentes : le calcul s'en passe, et on le dit.
    pub problems: Vec<String>,
}

/// Une grappe, ou une enceinte posée.
pub struct PlacedSystem<'a> {
    pub id: &'a str,
    pub name: &'a str,
    /// Position au sol, m.
    pub x: f64,
    pub y: f64,
    pub azimuth_deg: f64,
    /// Gain général, dB, déjà compté dans `sources`.
    pub gain_db: f64,
    /// Ce qu'elle reçoit du programme. Ne compte que pour l'écoute.
    pub matrix: Matrix,
    pub enabled: bool,
    /// Contient au moins un sub, même si elle n'a pas pu être posée.
    pub has_subs: bool,
    /// Du haut vers le bas. Vide : elle n'a pas pu être posée.
    pub sources: Vec<PlacedSource<'a>>,
    /// Coins des caisses, pour cadrer une coupe.
    pub corners: Vec<DVec3>,
}

pub struct PlayingModel<'a> {
    pub name: &'a str,
    pub balloons: &'a Balloons,
}

/// La cible demandée. `group` : `None` si le groupe n'existe plus.
pub struct AimedTarget<'a> {
    pub settings: SceneTarget,
    pub group: Option<&'a TargetGroup>,
}

impl PlacedSystem<'_> {
    fn plays(&self) -> bool {
        self.enabled && !self.sources.is_empty()
    }
}

/// Une grappe ou une enceinte posée seule, vue par l'autofilter.
#[derive(Clone, Copy)]
pub(crate) struct Tuned<'s, 'a> {
    pub system: &'s PlacedSystem<'a>,
    /// Posée seule, sans grappe.
    pub alone: bool,
}

impl Tuned<'_, '_> {
    /// Cette enceinte reçoit-elle un FIR ? Dans une grappe, les guides seulement ; posée
    /// seule, tout sauf un sub.
    pub fn filters(&self, source: &PlacedSource) -> bool {
        if self.alone { !source.is_sub() } else { source.is_guide() }
    }
}

impl<'a> SoundScene<'a> {
    /// Le grave calculé comme une onde, s'il vaut ici : chaque source y a sa vraie phase.
    pub(crate) fn usable_waves(&self) -> Option<&Waves> {
        self.waves.as_deref().filter(|_| self.phase == Phase::Real)
    }

    /// Les grappes qui jouent.
    pub fn active_arrays(&self) -> Vec<&PlacedSystem<'a>> {
        self.arrays.iter().filter(|a| a.plays()).collect()
    }

    /// Les enceintes posées qui jouent.
    pub fn active_cabinets(&self) -> Vec<&PlacedSystem<'a>> {
        self.cabinets.iter().filter(|c| c.plays()).collect()
    }

    /// Ce que l'autofilter regarde : les grappes, puis les enceintes posées seules, qui jouent.
    /// Un sub posé n'en fait pas partie : ses bandes commencent au-dessus de lui.
    pub(crate) fn tuned(&self) -> Vec<Tuned<'_, 'a>> {
        let arrays = self.active_arrays().into_iter().map(|system| Tuned { system, alone: false });
        let cabinets = self.active_cabinets().into_iter().map(|system| Tuned { system, alone: true });
        arrays.chain(cabinets.filter(|c| c.system.sources.iter().any(|s| c.filters(s)))).collect()
    }

    /// Tout ce qui joue.
    pub fn sources(&self) -> impl Iterator<Item = &PlacedSource<'a>> {
        self.active().flat_map(|s| &s.sources)
    }

    /// Grappes, puis enceintes posées, qui jouent.
    pub(crate) fn active(&self) -> impl Iterator<Item = &PlacedSystem<'a>> {
        self.arrays.iter().chain(&self.cabinets).filter(|s| s.plays())
    }

    /// D'où part la décroissance régulière : le haut de chaque grappe, à défaut
    /// les enceintes posées, à défaut les subs.
    pub fn origins(&self) -> Vec<DVec3> {
        let arrays = origins(&self.active_arrays());
        if !arrays.is_empty() {
            return arrays;
        }
        let (subs, others): (Vec<&PlacedSource>, Vec<_>) = self.sources().partition(|s| s.is_sub());
        let from = if others.is_empty() { subs } else { others };
        from.iter().map(|s| s.origin).collect()
    }
}

/// Le haut de chaque grappe, subs exclus : une grappe de subs ne couvre rien.
pub(crate) fn origins(active: &[&PlacedSystem]) -> Vec<DVec3> {
    active.iter().filter_map(|a| a.sources.iter().find(|s| !s.is_sub())).map(|s| s.origin).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SurfaceRole {
    /// Zone d'écoute : c'est elle qui fixe le niveau de référence.
    Audience,
    /// Mur, plafond, façade : on y lit le niveau, sans le viser.
    Wall,
    /// Zone à épargner.
    Avoid,
}

/// Une surface plane trapézoïdale. Une seule forme couvre parterre, gradin,
/// balcon et mur : seule l'inclinaison change (0° à plat, 90° vertical).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Surface {
    pub id: String,
    pub name: String,
    pub role: SurfaceRole,
    /// Milieu du bord avant (ou du bord bas d'un mur), m.
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Direction dans laquelle la surface s'étend, degrés depuis `x`.
    pub azimuth_deg: f64,
    /// Pente, degrés : 0 à plat, 90 vertical.
    pub incline_deg: f64,
    /// Longueur le long de la pente, m.
    pub length: f64,
    pub front_width: f64,
    pub rear_width: f64,
    /// Hauteur d'oreille au-dessus de la surface, m (0 pour un mur).
    pub ear_height: f64,
    pub enabled: bool,
    /// Plafond : niveau à ne jamais dépasser, dB par rapport à la moyenne du
    /// public dans la même bande. `None` : pas de plafond.
    pub max_relative_db: Option<f64>,
    /// Niveaux d'écoute voulus au bord avant et au bord arrière, dB(A). `None` :
    /// déduits de la distance aux subs.
    pub target_levels_dba: Option<[f64; 2]>,
}

/// La cible d'une scène : un groupe de la bibliothèque, au niveau voulu en un
/// point de référence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneTarget {
    pub group_id: String,
    /// Niveau d'écoute voulu à la distance de référence, dB(A).
    pub level_dba: f64,
    /// Distance aux subs où ce niveau est voulu, m.
    pub reference_m: f64,
    /// Baisse des subs par doublement de distance, dB.
    pub drop_per_doubling_db: f64,
}

impl SceneTarget {
    pub fn check(&self) -> Result<(), String> {
        let ok = (50.0..=130.0).contains(&self.level_dba)
            && (1.0..=500.0).contains(&self.reference_m)
            && (0.0..=6.0).contains(&self.drop_per_doubling_db);
        ok.then_some(()).ok_or_else(|| {
            "target hors domaine : niveau 50 à 130 dB(A), référence 1 à 500 m, baisse 0 à 6 dB".into()
        })
    }
}

/// Réglages de l'autofilter. Rien n'y dépend d'un modèle d'enceinte.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "SavedAutofilter")]
pub struct AutofilterSettings {
    pub enabled: bool,
    /// Les FIR n'agissent pas en dessous, Hz : ils y restent à plat.
    pub fir_min_hz: f64,
    pub sample_rate_hz: f64,
    /// Coefficients de chaque FIR. Avec la fréquence d'échantillonnage, ils fixent sa finesse
    /// dans le grave et son retard.
    pub taps: usize,
    /// Atténuation maximale d'une boîte, dB (positive).
    pub max_attenuation_db: f64,
    /// Boîtes consécutives sur un même canal d'ampli : elles partagent leur FIR.
    pub boxes_per_channel: usize,
}

/// Tel qu'enregistré. Avant `fir_min_hz`, un projet portait le raccord de son enceinte, et les
/// FIR commençaient une demi-octave au-dessus : ils commencent toujours là.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedAutofilter {
    enabled: Option<bool>,
    fir_min_hz: Option<f64>,
    crossover_hz: Option<f64>,
    sample_rate_hz: Option<f64>,
    taps: Option<usize>,
    max_attenuation_db: Option<f64>,
    boxes_per_channel: Option<usize>,
}

impl From<SavedAutofilter> for AutofilterSettings {
    fn from(s: SavedAutofilter) -> Self {
        let usual = Self::default();
        let before = s.crossover_hz.map(|f| (1.5 * f).clamp(FIR_MIN_HZ[0], FIR_MIN_HZ[1]));
        Self {
            enabled: s.enabled.unwrap_or(usual.enabled),
            fir_min_hz: s.fir_min_hz.or(before).unwrap_or(usual.fir_min_hz),
            sample_rate_hz: s.sample_rate_hz.unwrap_or(usual.sample_rate_hz),
            taps: s.taps.unwrap_or(usual.taps),
            max_attenuation_db: s.max_attenuation_db.unwrap_or(usual.max_attenuation_db),
            boxes_per_channel: s.boxes_per_channel.unwrap_or(usual.boxes_per_channel),
        }
    }
}

impl Default for AutofilterSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            fir_min_hz: 600.0,
            sample_rate_hz: 96_000.0,
            taps: 512,
            max_attenuation_db: 6.0,
            boxes_per_channel: 1,
        }
    }
}

const FIR_MIN_HZ: [f64; 2] = [100.0, 2000.0];
/// Celles des processeurs.
const SAMPLE_RATES_HZ: [f64; 5] = [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0];

impl AutofilterSettings {
    pub fn check(&self) -> Result<(), String> {
        let ok = (FIR_MIN_HZ[0]..=FIR_MIN_HZ[1]).contains(&self.fir_min_hz)
            && SAMPLE_RATES_HZ.contains(&self.sample_rate_hz)
            && (32..=8192).contains(&self.taps)
            && (0.0..=24.0).contains(&self.max_attenuation_db)
            && (1..=4).contains(&self.boxes_per_channel);
        ok.then_some(()).ok_or_else(|| {
            "autofilter hors domaine : Fmin 100 à 2000 Hz, échantillonnage 44,1 à 192 kHz, 32 à 8192 taps, atténuation 0 à 24 dB, 1 à 4 boîtes par canal".into()
        })
    }
}

/// Nombre maximal de points par surface : borne le temps de calcul quelle que
/// soit la taille de la salle.
const MAX_POINTS_PER_SURFACE: f64 = 6000.0;

/// Points de calcul d'une surface, rangés par lignes de `columns` points, de
/// l'avant vers l'arrière.
#[derive(Clone, Debug)]
pub struct SurfaceGrid {
    pub columns: usize,
    pub rows: usize,
    pub points: Vec<DVec3>,
}

impl Surface {
    pub fn check(&self) -> Result<(), String> {
        let finite = [
            self.x, self.y, self.z, self.azimuth_deg, self.incline_deg,
            self.length, self.front_width, self.rear_width, self.ear_height,
        ]
        .iter()
        .all(|v| v.is_finite())
            && self.max_relative_db.is_none_or(f64::is_finite)
            && self.target_levels_dba.is_none_or(|l| l.iter().all(|v| (30.0..=140.0).contains(v)));
        let sized = self.length > 0.0
            && self.front_width >= 0.0
            && self.rear_width >= 0.0
            && self.front_width.max(self.rear_width) > 0.0;
        (finite && sized)
            .then_some(())
            .ok_or_else(|| format!("surface « {} » : dimensions invalides", self.name))
    }

    /// Les quatre coins, hauteur d'oreille comprise.
    pub fn corners(&self) -> [DVec3; 4] {
        [self.at(-0.5, 0.0), self.at(0.5, 0.0), self.at(0.5, 1.0), self.at(-0.5, 1.0)]
    }

    /// Point de la surface : `u` de −0,5 à 0,5 en largeur, `v` de 0 à 1 en
    /// longueur, hauteur d'oreille comprise.
    fn at(&self, u: f64, v: f64) -> DVec3 {
        let (sa, ca) = self.azimuth_deg.to_radians().sin_cos();
        let (si, ci) = self.incline_deg.to_radians().sin_cos();
        let along = DVec3::new(ca * ci, sa * ci, si);
        let across = DVec3::new(-sa, ca, 0.0);
        let width = self.front_width + (self.rear_width - self.front_width) * v;
        DVec3::new(self.x, self.y, self.z + self.ear_height)
            + along * (self.length * v)
            + across * (width * u)
    }

    /// Fraction de la longueur où tombe un point, 0 au bord avant.
    pub fn fraction_at(&self, p: DVec3) -> f64 {
        let start = self.at(0.0, 0.0);
        let along = self.at(0.0, 1.0) - start;
        ((p - start).dot(along) / along.length_squared()).clamp(0.0, 1.0)
    }

    /// Grille au pas demandé, bords compris. Le pas est élargi si la surface
    /// dépasserait `MAX_POINTS_PER_SURFACE`.
    pub fn grid(&self, spacing_m: f64) -> SurfaceGrid {
        let width = self.front_width.max(self.rear_width);
        let floor = (width * self.length / MAX_POINTS_PER_SURFACE).sqrt();
        let spacing = spacing_m.max(floor).max(0.05);
        // Bornés aussi séparément : une bande très étroite ne passe pas par
        // le plancher d'aire.
        let count = |size: f64| ((size / spacing).ceil() as usize).clamp(1, 600) + 1;
        let (columns, rows) = (count(width), count(self.length));
        let mut points = Vec::with_capacity(columns * rows);
        for r in 0..rows {
            let v = r as f64 / (rows - 1) as f64;
            for c in 0..columns {
                points.push(self.at(c as f64 / (columns - 1) as f64 - 0.5, v));
            }
        }
        SurfaceGrid { columns, rows, points }
    }
}
