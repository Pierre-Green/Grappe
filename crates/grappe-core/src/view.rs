//! La géométrie d'une enceinte, en 3D, prête à dessiner.
//!
//! La statique est plane : ses trous sont cotés dans le plan des flancs. Ils sont
//! montrés ici sur les deux flancs, à la demi-largeur, faute de cote latérale.

use crate::cabinet::CabinetModel;
use crate::equipment::fingerprint;
use crate::speaker::SpeakerModel;
use glam::DVec3;
use grappe_acoustics::sheet::{CabinetKind, WaveguideFront};
use grappe_acoustics::balloons::generate::{AxisResponse, Recipe};
use grappe_acoustics::source::Pattern;
use grappe_acoustics::{Low, Measured};
use grappe_loudspeaker::set::Levels;
use grappe_loudspeaker::{axes, MeasurementSet, Mic, SpeakerData};
use grappe_rigging::speaker::{speaker_outline, SpeakerGeometry};
use grappe_rigging::vector::Vec2;
use serde::Serialize;

/// Ce relevé sert au ballon fabriqué : pour sa forme, ou pour sa réponse dans l'axe.
pub(crate) fn in_balloon(m: &MeasurementSet) -> bool {
    m.prediction_hz.is_some() || m.axis.is_some()
}

/// Le grave seul ne dit rien de la réponse de l'enceinte entière.
fn gives_axis(m: &MeasurementSet, low: bool) -> bool {
    m.axis.is_some() && !(low && m.is_low())
}

/// La fiche décrite, qu'elle se vole ou se pose.
pub enum Subject<'a> {
    Speaker(&'a SpeakerModel),
    Cabinet(&'a CabinetModel),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SpeakerKind {
    LineSource,
    Cca,
    PointSource,
    Subwoofer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RiggingRole {
    /// Charnière avant.
    Hinge,
    /// Trous de réglage d'angle.
    Crown,
    Anchor,
    Latch,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RiggingPoint {
    pub name: String,
    pub role: RiggingRole,
    /// Le même trou, flanc gauche puis flanc droit, mm.
    pub positions_mm: [DVec3; 2],
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginView {
    pub id: String,
    pub position_mm: DVec3,
    /// Avant, gauche, haut : le repère où se lisent plateau et roulis.
    pub axes: [DVec3; 3],
}

/// La bouche d'un guide telle que la calcule la prédiction : une ligne verticale,
/// et non un point, centrée sur la face avant.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MouthView {
    pub centre_mm: DVec3,
    pub height_mm: f64,
    /// Rayon vertical du front d'onde. `None` : cylindre droit.
    pub radius_mm: Option<f64>,
    pub half_coverage_deg: f64,
    /// Sous ce raccord, ce n'est plus le guide qui joue. `None` : toujours lui.
    pub omni_below_hz: Option<f64>,
}

/// Repère de l'enceinte, mm.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerView {
    pub id: String,
    pub name: String,
    pub kind: SpeakerKind,
    /// Largeur, hauteur, profondeur.
    pub size_mm: [f64; 3],
    pub mass_kg: f64,
    /// `None` : la fiche ne le donne pas.
    pub centre_of_gravity_mm: Option<DVec3>,
    /// Flanc gauche puis droit : avant haut, arrière haut, arrière bas, avant bas.
    pub corners_mm: [DVec3; 8],
    /// Centre de la face avant : l'origine qu'utilise la prédiction.
    pub front_mm: DVec3,
    pub rigging: Vec<RiggingPoint>,
    /// Angles de réglage possibles sous l'enceinte, degrés.
    pub splays_deg: Vec<f64>,
    pub origins: Vec<OriginView>,
    /// `None` : source ponctuelle, ou fiche acoustique incomplète.
    pub mouth: Option<MouthView>,
}

/// Le plan de la statique a x vers l'arrière et y vers le haut.
fn lift(p: Vec2, y: f64) -> DVec3 {
    DVec3::new(-p.x, y, p.y)
}

impl Subject<'_> {
    pub fn id(&self) -> &str {
        match self {
            Subject::Speaker(s) => &s.id,
            Subject::Cabinet(c) => &c.id,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Subject::Speaker(s) => &s.name,
            Subject::Cabinet(c) => &c.name,
        }
    }

    fn kind(&self) -> SpeakerKind {
        let direct = match self {
            Subject::Speaker(s) => s.acoustics.direct.map(|d| d.kind),
            Subject::Cabinet(c) => Some(c.kind),
        };
        match (direct, self) {
            (Some(CabinetKind::Subwoofer), _) => SpeakerKind::Subwoofer,
            (Some(CabinetKind::PointSource), _) => SpeakerKind::PointSource,
            (None, Subject::Speaker(s))
                if s.acoustics.wg_front == WaveguideFront::ConstantCurvature =>
            {
                SpeakerKind::Cca
            }
            _ => SpeakerKind::LineSource,
        }
    }

    fn size_mm(&self) -> [f64; 3] {
        match self {
            Subject::Speaker(s) => [s.width, s.mechanical.height, s.mechanical.depth],
            Subject::Cabinet(c) => [c.width, c.height, c.depth],
        }
    }

    fn corners_mm(&self) -> [DVec3; 8] {
        let [width, height, depth] = self.size_mm();
        let side = match self {
            Subject::Speaker(s) => speaker_outline(&s.mechanical),
            Subject::Cabinet(_) => {
                let (d, h) = (depth / 2.0, height / 2.0);
                [Vec2::new(-d, h), Vec2::new(d, h), Vec2::new(d, -h), Vec2::new(-d, -h)]
            }
        };
        std::array::from_fn(|i| lift(side[i % 4], if i < 4 { width / 2.0 } else { -width / 2.0 }))
    }

    /// Centre de la face avant : l'origine qu'utilise la prédiction.
    pub fn front_mm(&self) -> DVec3 {
        let c = self.corners_mm();
        (c[0] + c[3] + c[4] + c[7]) / 4.0
    }

    fn mouth(&self) -> Option<MouthView> {
        let Subject::Speaker(s) = self else { return None };
        let Ok((Pattern::Guide(mouth), _)) = Pattern::from_speaker(&s.acoustics) else { return None };
        Some(MouthView {
            centre_mm: self.front_mm(),
            // La sortie du guide telle qu'on la voit : la hauteur équivalente du calcul
            // n'est qu'un ajustement, trompeur une fois dessiné sur la caisse.
            height_mm: Some(s.acoustics.wg_output_height).filter(|h| *h > 0.0).unwrap_or(mouth.height_m * 1000.0),
            radius_mm: mouth.radius_m.map(|r| r * 1000.0),
            half_coverage_deg: mouth.half_coverage_deg,
            omni_below_hz: mouth.omni_below_hz,
        })
    }

    /// Un dossier vide pour cette enceinte.
    pub fn new_data(&self) -> SpeakerData {
        SpeakerData::new(self.id(), self.front_mm())
    }

    /// Rayonnement de la fiche, et sa bande utile.
    pub fn pattern(&self) -> Result<(Pattern, Option<[f64; 2]>), String> {
        match self {
            Subject::Speaker(s) => Pattern::from_speaker(&s.acoustics),
            Subject::Cabinet(c) => {
                c.check()?;
                Ok((Pattern::direct(c.kind, c.coverage_horizontal_deg, c.coverage_vertical_deg), Some(c.band_hz)))
            }
        }
    }

    /// Empreinte de tout ce dont dépend un ballon fabriqué.
    pub fn balloon_basis(&self, data: &SpeakerData) -> Result<String, String> {
        // À augmenter si le générateur change ce qu'il écrit.
        const GENERATOR: u32 = 4;
        let (pattern, band_hz) = self.pattern()?;
        // Un relevé ne change plus une fois écrit : son identifiant suffit.
        let used: Vec<_> = data.measurements.iter().filter(|m| m.prediction_hz.is_some())
            .map(|m| (&m.id, m.symmetry, m.prediction_hz, m.far_field, m.level)).collect();
        // Arrondi : relire un nombre d'un fichier peut en changer la dernière décimale.
        let low = Low::set(pattern, data).is_some();
        let mut basis = format!("{GENERATOR} {pattern:.6?} {band_hz:.6?} {:.6?} {used:.6?}", self.front_mm());
        if let Some(m) = data.measurements.iter().find(|m| gives_axis(m, low)) {
            basis += &format!(" axe {} {}", m.id, m.far_field);
        }
        // Le grave relevé à part dépend aussi de là où il a été mesuré.
        if let Some(m) = Low::set(pattern, data) {
            let from = data.origins.iter().find(|o| o.id == m.origin_id).map(|o| (o.position_mm, o.azimuth_deg, o.elevation_deg));
            basis += &format!(" grave {} {from:.6?}", m.id);
        }
        Ok(fingerprint(basis.as_bytes()))
    }

    /// Fabrique le ballon de l'enceinte : le `.grain`, prêt à ranger. `open` lit les positions
    /// et les niveaux d'un relevé. Le premier de la liste qui en a une donne la réponse dans l'axe.
    pub fn balloon(
        &self,
        data: &SpeakerData,
        mut open: impl FnMut(&MeasurementSet) -> Result<(Vec<Mic>, Levels), String>,
    ) -> Result<Vec<u8>, String> {
        let (pattern, band_hz) = self.pattern()?;
        let measured = Measured::new(pattern, data, &mut open)?;
        let front = self.front_mm() / 1000.0;
        let low = Low::new(pattern, data, front, &mut open)?;
        let axis = data.measurements.iter().filter(|m| gives_axis(m, low.is_some())).find_map(|m| Some((m, m.axis.as_ref()?)));
        let axis = axis.map(|(m, curve)| {
            AxisResponse::measured(curve, m.far_field, pattern, band_hz).map_err(|e| format!("relevé « {} » : {e}", m.name))
        }).transpose()?;
        let synthetic = data.measurements.iter().any(|m| in_balloon(m) && m.simulated);
        Recipe { id: self.id(), name: self.name(), pattern, band_hz, front, measured: measured.as_ref(), low: low.as_ref(), axis: axis.as_ref(), synthetic }.grain()
    }

    pub fn view(&self, data: &SpeakerData) -> SpeakerView {
        let half = self.size_mm()[0] / 2.0;
        let mut rigging = Vec::new();
        let (mass_kg, centre, splays) = match self {
            Subject::Cabinet(c) => (c.mass_kg, None, Vec::new()),
            Subject::Speaker(s) => {
                let g = SpeakerGeometry::compute(&s.mechanical);
                let mut add = |name: String, role, p: Vec2| {
                    rigging.push(RiggingPoint { name, role, positions_mm: [lift(p, half), lift(p, -half)] })
                };
                add("Charnière haute".into(), RiggingRole::Hinge, g.ht);
                add("Charnière basse".into(), RiggingRole::Hinge, g.hb);
                add("Ancrage".into(), RiggingRole::Anchor, g.anchor_local);
                add("Verrou".into(), RiggingRole::Latch, g.latch_local);
                let splays = &s.mechanical.splay_grid;
                for splay in splays {
                    let label = format!("Couronne {splay}°").replace('.', ",");
                    add(label, RiggingRole::Crown, g.crown(*splay));
                }
                let [x, y] = s.mechanical.cg;
                (s.mechanical.mass_kg, Some(lift(Vec2::new(x, y), 0.0)), splays.clone())
            }
        };
        let origins = data.origins.iter().map(|o| OriginView {
            id: o.id.clone(),
            position_mm: o.position_mm.into(),
            axes: axes(o.azimuth_deg, o.elevation_deg),
        });
        SpeakerView {
            id: self.id().into(),
            name: self.name().into(),
            kind: self.kind(),
            size_mm: self.size_mm(),
            mass_kg,
            centre_of_gravity_mm: centre,
            corners_mm: self.corners_mm(),
            front_mm: self.front_mm(),
            rigging,
            splays_deg: splays,
            origins: origins.collect(),
            mouth: self.mouth(),
        }
    }
}
