//! Le dossier d'une enceinte : son modèle 3D, ses origines acoustiques et ses
//! mesures. C'est l'équivalent ouvert d'un GLL ; `docs/format-enceinte.md` décrit
//! les fichiers.
//!
//! Ce crate ne connaît ni les fiches, ni la statique, ni la prédiction : ajouter une
//! mesure ne peut pas changer une charge.
//!
//! **Repère de l'enceinte.** Celui de la salle : x vers l'avant, y vers la gauche,
//! z vers le haut, origine au centre de la caisse. Longueurs en mm. Une direction
//! se donne en azimut (positif vers la gauche) et élévation (positive vers le
//! haut). Un micro se range en angle hors axe et rotation, la grille des ballons ;
//! il se lit et se place en horizontal et vertical (`MicAngles`).
//!
//! - `response` : une courbe, et comment la simplifier ;
//! - `set` : le fichier binaire d'un relevé, des milliers de positions ;
//! - `import` : lire les fichiers de mesure des autres logiciels ;
//! - `directivity` : ballon, coupes et ouverture tirés d'un relevé.

pub mod directivity;
pub mod import;
pub mod response;
pub mod set;

use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerData {
    pub format_version: u32,
    /// Fiche décrite, line source, sub ou point source.
    pub speaker_id: String,
    pub mesh: Option<Mesh>,
    /// Points d'où partent les mesures ; toujours au moins un.
    pub origins: Vec<Origin>,
    pub measurements: Vec<MeasurementSet>,
    /// Ballons complexes, importés ou fabriqués : la prédiction ne lit qu'eux.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balloons: Option<BalloonFile>,
}

/// Un `.grain` à ballons (`docs/grain/spec-0.1.md`), gardé tel quel dans le dossier. Son
/// repère est celui de l'enceinte, en mètres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BalloonFile {
    /// Nom du fichier, dans le dossier de l'enceinte.
    pub file: String,
    /// Fichier d'où il vient.
    pub source: String,
    /// Version de l'élément qui joue. `None` : il n'en a qu'une.
    #[serde(default)]
    pub variant: Option<String>,
    // Résumé du fichier, pour l'afficher sans l'ouvrir.
    pub variants: Vec<String>,
    pub band_hz: [f64; 2],
    pub synthetic: bool,
    /// Fabriqué par l'application : empreinte de la fiche et des relevés d'alors. Si elle
    /// n'est plus la leur, le ballon est périmé. `None` : importé.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_from: Option<String>,
}

/// Le modèle 3D et sa pose dans le repère de l'enceinte.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mesh {
    /// Nom du fichier, dans le dossier de l'enceinte.
    pub file: String,
    /// Taille d'une unité du fichier, mm.
    pub unit_mm: f64,
    /// Rotations autour de x, y puis z, degrés.
    pub rotation_deg: [f64; 3],
    pub offset_mm: [f64; 3],
}

/// Un point de référence acoustique et la direction de son axe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Origin {
    pub id: String,
    pub name: String,
    pub position_mm: [f64; 3],
    pub azimuth_deg: f64,
    pub elevation_deg: f64,
}

/// Où était le micro, vu de l'origine, tel que rangé dans un relevé : l'écart à
/// l'axe (`plateau`), et de quel côté (`roll`). L'interface montre `MicAngles`.
///
/// Plateau 0 : dans l'axe ; 180 : derrière. Roulis 0 : micro à gauche de
/// l'enceinte ; 90 : au-dessus ; 180 : à droite ; 270 : en dessous.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mic {
    /// 0 à 180.
    pub plateau_deg: f64,
    /// 0 inclus à 360 exclu.
    pub roll_deg: f64,
    pub distance_m: f64,
}

/// La même place, comme on la dit : de combien à gauche, de combien en haut.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MicAngles {
    /// −180 à 180, positif à gauche.
    pub horizontal_deg: f64,
    /// −90 à 90, positif en haut. Au-delà, on passe derrière par le dessus.
    pub vertical_deg: f64,
    pub distance_m: f64,
}

/// Ce qu'on peut déduire d'un relevé partiel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Symmetry {
    None,
    /// Gauche et droite identiques.
    LeftRight,
    /// Haut et bas identiques.
    TopBottom,
    /// Les deux : un quart de sphère suffit.
    Quarter,
}

/// Ce que valent les niveaux d'une mesure.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Level {
    /// dB SPL à la position du micro, pour cette tension d'entrée (V efficaces).
    Spl { input_volts: f64 },
    /// Seuls les écarts comptent.
    Relative,
}

/// Un relevé : une voie, une origine, autant de positions qu'on veut. Positions
/// et courbes sont dans son fichier binaire, `measurements/<id>.set`, qu'on ne
/// modifie plus une fois écrit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeasurementSet {
    pub id: String,
    pub name: String,
    pub origin_id: String,
    pub level: Level,
    /// Ce qui jouait : « Complet », « Aigu », « Grave »…
    pub way: String,
    pub symmetry: Symmetry,
    /// Fréquences où la prédiction s'en sert. `None` : gardé pour consultation.
    #[serde(default)]
    pub prediction_hz: Option<[f64; 2]>,
    /// Polaires ramenées à l'infini, comme en sort une simulation : la distance
    /// des micros ne compte pas.
    #[serde(default)]
    pub far_field: bool,
    /// La réponse dans l'axe, quand le ballon fabriqué doit la reprendre. Recopiée ici : un
    /// projet n'embarque que des relevés réduits, sans leur phase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<AxisCurve>,
    /// Sorti de l'enceinte simulée de l'assistant : il ne décrit aucun matériel.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub simulated: bool,
    /// Fichier ou dossier d'où il vient.
    pub source: String,
    // Résumé du fichier, pour l'afficher sans l'ouvrir.
    pub positions: usize,
    pub band_hz: [f64; 2],
    pub has_phase: bool,
}

/// Une réponse dans l'axe, trajet retiré de la phase.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AxisCurve {
    pub frequencies_hz: Vec<f64>,
    pub levels_db: Vec<f64>,
    #[serde(default)]
    pub phases_deg: Option<Vec<f64>>,
    /// Où était le micro, m.
    pub distance_m: f64,
}

impl MeasurementSet {
    fn way_is(&self, name: &str) -> bool {
        self.way.trim().to_lowercase() == name
    }

    /// Les haut-parleurs de grave seuls : la phase de ce relevé sert aussi au ballon.
    pub fn is_low(&self) -> bool {
        self.way_is("grave")
    }

    /// Toutes les voies jouaient.
    pub fn is_whole(&self) -> bool {
        self.way_is("complet")
    }
}

impl AxisCurve {
    /// Bien plus qu'une courbe à 1/48 d'octave.
    const MOST: usize = 5000;

    pub fn new(response: response::Response, distance_m: f64) -> Self {
        // Le centième suffit, et le dossier reste lisible.
        let tidy = |v: Vec<f64>| v.into_iter().map(|v| (v * 100.0).round() / 100.0).collect();
        Self {
            frequencies_hz: response.frequencies_hz.into_iter().map(|f| (f * 1000.0).round() / 1000.0).collect(),
            levels_db: tidy(response.levels_db),
            phases_deg: response.phases_deg.map(tidy),
            distance_m,
        }
    }

    fn check(&self) -> bool {
        let (hz, n) = (&self.frequencies_hz, self.frequencies_hz.len());
        let finite = |v: &[f64]| v.len() == n && v.iter().all(|v| v.is_finite());
        (2..=Self::MOST).contains(&n)
            && hz[0] > 0.0
            && hz.windows(2).all(|w| w[0] < w[1])
            && finite(hz)
            && finite(&self.levels_db)
            && self.phases_deg.as_deref().is_none_or(finite)
            && (0.001..=1000.0).contains(&self.distance_m)
    }
}

/// Un identifiant sert de nom de fichier : rien qui puisse sortir du dossier.
pub fn check_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty()
        && id.len() <= 100
        && !id.starts_with('.')
        && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    ok.then_some(()).ok_or_else(|| format!("identifiant refusé : « {id} »"))
}

/// Repère droit porté par une direction : avant, gauche, haut.
pub fn axes(azimuth_deg: f64, elevation_deg: f64) -> [DVec3; 3] {
    let ((sa, ca), (se, ce)) =
        (azimuth_deg.to_radians().sin_cos(), elevation_deg.to_radians().sin_cos());
    let forward = DVec3::new(ce * ca, ce * sa, se);
    let left = DVec3::new(-sa, ca, 0.0);
    [forward, left, forward.cross(left)]
}

impl Mic {
    /// Accepte les relevés de −180 à 180 comme de 0 à 360 : passé l'axe, le micro
    /// est de l'autre côté.
    pub fn new(plateau_deg: f64, roll_deg: f64, distance_m: f64) -> Self {
        let turn = (plateau_deg + 180.0).rem_euclid(360.0) - 180.0;
        // −180 et 180 sont la même place.
        let side = if turn < 0.0 && turn > -180.0 { 180.0 } else { 0.0 };
        Self {
            plateau_deg: turn.abs(),
            roll_deg: (roll_deg + side).rem_euclid(360.0),
            distance_m,
        }
    }

    pub fn from_angles(a: &MicAngles) -> Self {
        let d = axes(a.horizontal_deg, a.vertical_deg)[0];
        // Sans arrondi, un sinus à 1e-17 près ferait un roulis de 359,99…° au lieu de 0.
        let tidy = |v: f64| (v * 1e6).round() / 1e6;
        let plateau_deg = tidy(d.y.hypot(d.z).atan2(d.x).to_degrees());
        let on_axis = plateau_deg == 0.0 || plateau_deg == 180.0;
        let roll = if on_axis { 0.0 } else { tidy(d.z.atan2(d.y).to_degrees()) };
        Self { plateau_deg, roll_deg: roll.rem_euclid(360.0), distance_m: a.distance_m }
    }

    pub fn angles(&self) -> MicAngles {
        let d = self.direction();
        let tidy = |v: f64| (v * 1e6).round() / 1e6 + 0.0;
        let vertical_deg = tidy(d.z.atan2(d.x.hypot(d.y)).to_degrees());
        // À la verticale, l'horizontal n'a plus de sens.
        let up = vertical_deg.abs() == 90.0;
        let horizontal = if up { 0.0 } else { tidy(d.y.atan2(d.x).to_degrees()) };
        MicAngles {
            horizontal_deg: if horizontal == -180.0 { 180.0 } else { horizontal },
            vertical_deg,
            distance_m: self.distance_m,
        }
    }

    /// Direction depuis l'origine : avant, gauche, haut.
    pub fn direction(&self) -> DVec3 {
        let ((sp, cp), (sr, cr)) =
            (self.plateau_deg.to_radians().sin_cos(), self.roll_deg.to_radians().sin_cos());
        DVec3::new(cp, sp * cr, sp * sr)
    }

    pub fn check(&self) -> bool {
        (0.0..=180.0).contains(&self.plateau_deg)
            && (0.0..360.0).contains(&self.roll_deg)
            && (0.001..=1000.0).contains(&self.distance_m)
    }
}

impl SpeakerData {
    /// Un dossier vide : une seule origine, celle qu'utilise la prédiction. `front_mm` :
    /// centre de la face avant.
    pub fn new(speaker_id: &str, front_mm: DVec3) -> Self {
        Self {
            format_version: FORMAT_VERSION,
            speaker_id: speaker_id.into(),
            mesh: None,
            origins: vec![Origin {
                id: "front".into(),
                name: "Centre de la face avant".into(),
                position_mm: front_mm.into(),
                azimuth_deg: 0.0,
                elevation_deg: 0.0,
            }],
            measurements: Vec::new(),
            balloons: None,
        }
    }

    /// Ni mesure, ni ballon, ni modèle 3D : rien à emporter.
    pub fn is_empty(&self) -> bool {
        self.mesh.is_none() && self.measurements.is_empty() && self.balloons.is_none()
    }

    pub fn check(&self) -> Result<(), String> {
        if self.format_version != FORMAT_VERSION {
            return Err(format!(
                "dossier d'enceinte au format {}, cette version lit le format {FORMAT_VERSION}",
                self.format_version
            ));
        }
        check_id(&self.speaker_id)?;
        let within = |v: f64, limit: f64| v.abs() <= limit;
        if let Some(m) = &self.mesh {
            check_id(&m.file)?;
            let ok = m.unit_mm > 0.0
                && m.unit_mm <= 1000.0
                && m.rotation_deg.iter().all(|v| within(*v, 360.0))
                && m.offset_mm.iter().all(|v| within(*v, 1e5));
            ok.then_some(()).ok_or("modèle 3D : unité, rotation ou décalage hors domaine")?;
        }
        if let Some(b) = &self.balloons {
            check_id(&b.file)?;
            let known = match &b.variant {
                Some(v) => b.variants.contains(v),
                None => b.variants.is_empty(),
            };
            known.then_some(()).ok_or("ballons : la variante choisie n'existe pas")?;
        }
        if self.origins.is_empty() {
            return Err("il faut au moins une origine acoustique".into());
        }
        let mut origins = HashSet::new();
        for o in &self.origins {
            let ok = o.position_mm.iter().all(|v| within(*v, 1e4))
                && within(o.azimuth_deg, 180.0)
                && within(o.elevation_deg, 90.0);
            if !ok || !origins.insert(o.id.as_str()) {
                return Err(format!("origine « {} » hors domaine ou en double", o.name));
            }
        }
        let mut ids = HashSet::new();
        for m in &self.measurements {
            check_id(&m.id)?;
            let level = match m.level {
                Level::Spl { input_volts } => input_volts > 0.0 && input_volts <= 1000.0,
                Level::Relative => true,
            };
            let used = m.prediction_hz.is_none_or(|[low, high]| low > 0.0 && low < high && high <= 100_000.0);
            if !used {
                return Err(format!("relevé « {} » : bande utilisée par la prédiction invalide", m.name));
            }
            if !m.axis.as_ref().is_none_or(AxisCurve::check) {
                return Err(format!("relevé « {} » : réponse dans l'axe invalide", m.name));
            }
            if !level || !origins.contains(m.origin_id.as_str()) || !ids.insert(m.id.as_str()) {
                return Err(format!("relevé « {} » : niveau ou origine invalide, ou en double", m.name));
            }
        }
        Ok(())
    }
}
