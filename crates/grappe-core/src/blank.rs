//! Une pièce créée de zéro : quelques cotes suffisent, le reste est une proposition qui
//! se monte. Elle reste `to_confirm` jusqu'à ce que son auteur ait relu toutes les cotes.
//!
//! La masse et la CMU ne se devinent pas : elles sont demandées, ou restent inconnues.

use crate::speaker::SpeakerModel;
use grappe_acoustics::gll::FrameSize;
use grappe_acoustics::sheet::{CabinetKind, DirectRadiation, SpeakerAcousticsModel, WaveguideFront};
use grappe_rigging::attachment::Attachments;
use grappe_rigging::bumper::{
    BumperBarGeometry, BumperBarMass, BumperBarModel, BumperCad, BumperCompatibility, BumperModel, BumperPins,
    BumperRearBar, BumperRigging,
};
use grappe_rigging::speaker::{
    fit_rear_bar, BarHole, BarHoles, Crown, Hinge, PolarHole, RearBar, SpeakerGeometry, SpeakerMechanicalModel,
};
use grappe_rigging::vector::{polar, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpeakerKind {
    LineSource,
    ConstantCurvature,
    Subwoofer,
    PointSource,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSpeaker {
    pub id: String,
    pub name: String,
    pub kind: SpeakerKind,
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    /// Dièdre total de la caisse, degrés.
    pub total_vertical_angle: f64,
    pub mass_kg: f64,
    /// La grappe tourne sur l'arrière des caisses et s'ouvre devant, comme avec des caisses à
    /// côtés droits : le jour entre deux arrières, mm. `None` : elle tourne sur l'avant.
    #[serde(default)]
    pub rear_gap_mm: Option<f64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewBumper {
    pub id: String,
    pub name: String,
    pub mass_kg: f64,
    /// Seul un bumper lu dans un fichier peut l'ignorer : elle s'affiche alors « inconnue ».
    pub wll_kg: Option<f64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewBar {
    pub id: String,
    pub name: String,
    pub length: f64,
    pub mass_kg: f64,
    pub wll_kg: f64,
}

/// Trou de charnière : recul depuis la face avant, et sous le dessus de la caisse.
const HINGE_INSET: f64 = 12.5;
const HINGE_DROP: f64 = 18.0;
const FRONT_GAP: f64 = 2.4;
/// Goupille de 12.
const HOLE: f64 = 12.08;
/// Deux trous voisins de la couronne, d'axe à axe : 2,2 diamètres.
const CROWN_PITCH: f64 = 27.0;
const LAST_SPLAY: f64 = 10.0;
/// Demi-largeur et bout de la barre arrière, autour de ses trous.
const BAR_EDGE: f64 = 20.0;
/// Entre un trou et le bord de la caisse.
const MARGIN: f64 = 25.0;

/// Demi-hauteur d'arrière en dessous de laquelle les trous n'ont plus la place.
const LEAST_REAR: f64 = 60.0;

/// Au centième : une cote de plan.
fn mm(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// Une boîte de line array lue dans un fichier de constructeur, qui donne ses angles mais pas
/// ses trous : ceux-ci restent une proposition, à relire. `joint` : celle qu'elle partage avec
/// d'autres boîtes, pour se goupiller avec elles.
pub fn array_box(
    new: &NewSpeaker, brand: &str, splays: Vec<f64>, coverage_deg: [f64; 2], from_hz: f64, joint: Option<&SharedJoint>,
) -> Result<SpeakerModel, String> {
    // Une ferrure dépasse parfois à l'arrière : le dièdre lu ne vaut alors rien.
    let new = &NewSpeaker { rear_gap_mm: joint.map_or(new.rear_gap_mm, SharedJoint::rear_gap_mm), ..new.clone() };
    let mut model = speaker(new).or_else(|_| speaker(&NewSpeaker { total_vertical_angle: 0.0, ..new.clone() }))?;
    model.brand = brand.into();
    model.acoustics.fs = from_hz;
    model.acoustics.directivity_horizontal = coverage_deg[0];
    if new.kind == SpeakerKind::ConstantCurvature {
        // Deux voisines se raccordent au plus grand angle prévu.
        model.acoustics.directivity_vertical = splays.iter().copied().fold(0.0, f64::max);
    }
    model.mechanical.splay_grid = splays;
    if let Some(joint) = joint {
        joint.apply(&mut model.mechanical)?;
    }
    model.check()?;
    Ok(model)
}

/// Une ferrure qui dépasse à l'arrière fausse le dièdre lu. Pour tourner sur l'avant jusqu'à
/// `widest_deg`, la caisse s'amincit au moins d'autant : on prend cet angle, ou le plus proche
/// qui laisse la place aux trous.
pub fn plausible(new: NewSpeaker, widest_deg: f64) -> NewSpeaker {
    if new.rear_gap_mm.is_some() || speaker(&new).is_ok() {
        return new;
    }
    let most = 2.0 * ((new.height / 2.0 - LEAST_REAR) / new.depth).atan().to_degrees();
    let angle = (widest_deg.min(most) * 10.0).floor() / 10.0;
    let other = NewSpeaker { total_vertical_angle: angle.max(0.0), ..new.clone() };
    if speaker(&other).is_ok() { other } else { new }
}

/// La même jonction pour des boîtes différentes. Vus de la goupille de charnière, les trous
/// tombent au même endroit sur toutes : ceux qui tiennent dans la plus petite.
#[derive(Clone, Debug)]
pub struct SharedJoint {
    smallest: NewSpeaker,
    /// De combien l'avant de cette boîte dépasse celui des autres versions de la même, mm : sa
    /// charnière recule d'autant.
    pub bulge_mm: f64,
}

impl SharedJoint {
    /// `None` : aucune de ces boîtes n'a la place pour des trous.
    pub fn of(boxes: &[NewSpeaker]) -> Option<Self> {
        // Une ferrure qui dépasse fausse le dièdre lu.
        let fair = |b: &NewSpeaker| [b.clone(), NewSpeaker { total_vertical_angle: 0.0, ..b.clone() }].into_iter().find(|b| speaker(b).is_ok());
        let smallest = boxes.iter().filter_map(fair).reduce(|a, b| NewSpeaker {
            height: a.height.min(b.height), depth: a.depth.min(b.depth), total_vertical_angle: a.total_vertical_angle.max(b.total_vertical_angle),
            rear_gap_mm: a.rear_gap_mm.zip(b.rear_gap_mm).map(|(a, b)| a.max(b)), ..a
        })?;
        Some(Self { smallest: fair(&smallest)?, bulge_mm: 0.0 })
    }

    /// Voir `NewSpeaker::rear_gap_mm`. Une fiche n'a qu'une charnière : dès qu'une des boîtes
    /// tourne sur l'avant, toutes le font.
    pub fn rear_gap_mm(&self) -> Option<f64> {
        self.smallest.rear_gap_mm
    }

    fn apply(&self, m: &mut SpeakerMechanicalModel) -> Result<(), String> {
        let like = speaker(&self.smallest)?.mechanical;
        if self.rear_gap_mm().is_none() {
            m.hinge.x += self.bulge_mm;
            m.hinge.edge_perp += self.bulge_mm;
        }
        let crown = like.total_vertical_angle / 2.0 + like.crown.splay0_angle;
        m.crown = Crown { splay0_angle: crown - m.total_vertical_angle / 2.0, ..like.crown };
        (m.anchor, m.latch, m.latch_offset) = (like.anchor, like.latch, like.latch_offset);
        cut_rear_bar(m);
        Ok(())
    }
}

/// La barre arrière à la longueur de ses trous.
fn cut_rear_bar(m: &mut SpeakerMechanicalModel) {
    fit_rear_bar(m);
    let bar = &mut m.rear_bar;
    bar.length = mm(bar.holes.crown_outer.along() + BAR_EDGE);
    bar.width_profile = vec![[0.0, 2.0 * BAR_EDGE], [bar.length, 2.0 * BAR_EDGE]];
    // Acier, trous non déduits.
    bar.mass_kg = mm(bar.length * 2.0 * BAR_EDGE * bar.thickness * 7.85e-6);
}

pub fn speaker(new: &NewSpeaker) -> Result<SpeakerModel, String> {
    let NewSpeaker { height, depth, total_vertical_angle, .. } = *new;
    let ha = total_vertical_angle / 2.0;
    // L'arrière de la caisse est moins haut que l'avant : tous les trous y tiennent.
    let rear = height / 2.0 - depth * ha.to_radians().tan();
    let at_rear = new.rear_gap_mm.is_some();
    // Devant, la barre penche davantage : son verrou a besoin de place.
    let bar_inset = BAR_EDGE + if at_rear { 27.0 } else { 7.0 };
    let radius = mm(depth - HINGE_INSET - bar_inset);
    if !(rear >= LEAST_REAR && radius >= 150.0) {
        return Err("cette caisse est trop petite, ou trop pointue, pour y proposer un accastillage".into());
    }
    let hinge = match new.rear_gap_mm {
        None => Hinge {
            x: HINGE_INSET - depth / 2.0,
            y: height / 2.0 - HINGE_DROP,
            joint_separation: height + FRONT_GAP,
            edge_perp: HINGE_INSET,
        },
        Some(gap) => Hinge {
            x: depth / 2.0 - HINGE_INSET,
            y: rear - HINGE_DROP,
            joint_separation: 2.0 * rear + gap.max(FRONT_GAP),
            edge_perp: depth - HINGE_INSET,
        },
    };
    // Demi-hauteur de la caisse là où est la barre, à l'opposé de la charnière.
    let half = if at_rear { height / 2.0 - bar_inset * ha.to_radians().tan() } else { rear };
    // Bras vertical d'un trou de couronne, vu de la goupille basse de bielle.
    let below = hinge.joint_separation - hinge.y;
    let angle = |rise: f64| (rise / radius).clamp(-1.0, 1.0).asin().to_degrees();
    let lowest = angle(below - half + MARGIN + 7.0);
    let last = (angle(below + half - MARGIN) - lowest).min(LAST_SPLAY);
    let step = (CROWN_PITCH / radius).to_degrees().ceil();
    let splay_grid = (0..).map(|i| f64::from(i) * step).take_while(|s| *s <= last).collect();
    // Quand l'angle grandit, les trous montent derrière ; devant, ils descendent.
    let toward = |rise_deg: f64| if at_rear { 180.0 - rise_deg } else { rise_deg };
    let splay0_angle = mm(toward(if at_rear { lowest + last } else { lowest }) - ha);

    let anchor_y = half - 45.0;
    let anchor = PolarHole { radius, angle_deg: mm(toward(angle(anchor_y - hinge.y))) };
    let latch_offset = (anchor_y + half - MARGIN).min(100.0);
    let ht = Vec2::new(hinge.x, hinge.y);
    let anchor_at = polar(ht, radius, anchor.angle_deg);
    let axis = (polar(ht, radius, ha + splay0_angle) - anchor_at).normalize();
    let latch = anchor_at - axis * latch_offset - ht;

    let none = BarHole([0.0, 0.0]);
    let mut model = SpeakerModel {
        id: new.id.clone(),
        name: new.name.trim().into(),
        brand: String::new(),
        width: new.width,
        mechanical: SpeakerMechanicalModel {
            depth,
            height,
            total_vertical_angle,
            mass_kg: new.mass_kg,
            cg: [0.0, 0.0],
            hinge,
            crown: Crown { radius, delta: 0.0, splay0_angle, inner_splays: vec![] },
            latch: PolarHole { radius: latch.norm(), angle_deg: latch.y.atan2(latch.x).to_degrees() },
            anchor,
            latch_offset,
            splay_grid,
            frame_hole_splay: 0.0,
            rear_face_x: depth / 2.0,
            rear_bar: RearBar {
                thickness: 10.0,
                length: 1.0,
                width_profile: vec![],
                rear_edge_offset: BAR_EDGE,
                hole_diameter: HOLE,
                holes: BarHoles { latch: BarHole([BAR_EDGE, 0.0]), anchor: none, crown_inner: none, crown_outer: none },
                mass_kg: 0.0,
                // S355.
                yield_strength: 355.0,
                ultimate_strength: 510.0,
            },
            // Une résistance ne se propose pas : à l'auteur de la donner.
            hardware: None,
        },
        acoustics: acoustics(new),
        compatible_below: vec![],
        attachments: Some(Attachments {
            top: Some(new.name.trim().into()),
            bottom: Some(new.name.trim().into()),
            flown: true,
            stacked: true,
            max_speakers_below: None,
        }),
        tags: vec![],
        to_confirm: true,
    };
    cut_rear_bar(&mut model.mechanical);
    model.check()?;
    Ok(model)
}

fn acoustics(new: &NewSpeaker) -> SpeakerAcousticsModel {
    let guide = SpeakerAcousticsModel {
        fs: 60.0,
        directivity_horizontal: 90.0,
        wg_output_height: mm(0.85 * new.height),
        ..Default::default()
    };
    let direct = |kind, band_hz, horizontal, vertical| SpeakerAcousticsModel {
        fs: 60.0,
        directivity_horizontal: horizontal,
        directivity_vertical: vertical,
        direct: Some(DirectRadiation { kind, band_hz }),
        ..Default::default()
    };
    match new.kind {
        SpeakerKind::LineSource => guide,
        SpeakerKind::ConstantCurvature => SpeakerAcousticsModel {
            wg_front: WaveguideFront::ConstantCurvature,
            directivity_vertical: new.total_vertical_angle,
            ..guide
        },
        SpeakerKind::Subwoofer => direct(CabinetKind::Subwoofer, [30.0, 100.0], 360.0, 360.0),
        SpeakerKind::PointSource => direct(CabinetKind::PointSource, [60.0, 18_000.0], 90.0, 60.0),
    }
}

/// Un bumper qui se goupille exactement sur cette enceinte.
pub fn bumper(new: &NewBumper, on: &SpeakerModel) -> Result<BumperModel, String> {
    const HEIGHT: f64 = 120.0;
    const GAP: f64 = 4.0;
    const LINK: f64 = 80.0;
    let geo = SpeakerGeometry::compute(&on.mechanical);
    let depth = on.mechanical.depth;
    let pins_y = geo.ht.y + LINK;
    let pin_height = pins_y - on.mechanical.height / 2.0 - GAP;
    // La barre arrière prolonge l'axe de la paire jusqu'à la hauteur des pions.
    let along = (geo.anchor_local - geo.latch_local).normalize();
    let reach = (pins_y - geo.anchor_local.y) / along.y;
    let rear_pin = geo.anchor_local.x + along.x * reach;
    let pins = BumperPins {
        front_from_front_mm: mm(geo.ht.x + depth / 2.0),
        rear_from_rear_mm: mm(depth / 2.0 - rear_pin),
        height_from_bottom_mm: mm(pin_height),
    };
    let fits = (0.0..=HEIGHT).contains(&pin_height) && pins.front_from_front_mm >= 0.0 && pins.rear_from_rear_mm >= 0.0;
    if !(fits && reach > 0.0) {
        return Err(format!("les trous de « {} » ne permettent pas de proposer un bumper : pars d'une copie", on.name));
    }
    let pitch = (depth / 10.0).round();
    let link = (0.28 * depth).round();
    let attachments = on.attachments.as_ref().map(|a| Attachments {
        // En stack l'enceinte pose sur lui, en vol elle pend dessous.
        top: a.bottom.clone(),
        bottom: a.top.clone(),
        flown: true,
        stacked: true,
        max_speakers_below: None,
    });
    let model = BumperModel {
        id: new.id.clone(),
        name: new.name.trim().into(),
        brand: on.brand.clone(),
        depth,
        width: None,
        offset_mm: 0.0,
        height: HEIGHT,
        pins,
        pivot_bar_usable_length_mm: LINK,
        speaker_gap_mm: GAP,
        rear_bars: vec![BumperRearBar { tilt_deg: 0.0, top_hole_along_mm: mm(reach), top_hole_lateral_mm: 0.0 }],
        rigging: BumperRigging {
            shackle_holes: (-3..=3).map(|i| [f64::from(i) * pitch, 90.0]).collect(),
            bar_link_holes: vec![[-link, 50.0], [link, 50.0]],
            wll_kg: new.wll_kg,
        },
        compatible_speakers: if attachments.is_some() {
            vec![]
        } else {
            vec![BumperCompatibility { speaker_model_id: on.id.clone(), flown: true, stacked: true }]
        },
        attachments,
        tags: on.tags.clone(),
        bumper_bar_id: None,
        cad: Some(BumperCad {
            mass_kg: new.mass_kg,
            cg_mm: [0.0, depth / 2.0, HEIGHT / 2.0],
            y_offset_mm: depth / 2.0,
            z_offset_mm: 0.0,
            pin_flank_x_mm: None,
            verified: false,
        }),
        to_confirm: true,
    };
    model.check()?;
    Ok(model)
}

/// Ce qu'un fichier de constructeur dit d'un cadre d'accroche, repère du bumper, mm : origine
/// au centre du dessus de l'enceinte, x vers l'arrière, y vers le haut.
#[derive(Clone, Debug, Default)]
pub struct FrameSheet {
    /// Vide : inconnus.
    pub pickups: Vec<[f64; 2]>,
    pub cg: Option<[f64; 2]>,
    pub mass_kg: Option<f64>,
    /// Son dessin. `None` : illisible, il prend les cotes de l'enceinte.
    pub size: Option<FrameSize>,
}

/// Le bumper d'un tel cadre. Ses trous de levage, sa masse et son centre de gravité viennent du
/// fichier ; la façon dont il se goupille sur l'enceinte reste une proposition.
pub fn framed_bumper(id: &str, name: &str, brand: &str, on: &SpeakerModel, others: &[&SpeakerModel], sheet: &FrameSheet) -> Result<BumperModel, String> {
    let new = NewBumper { id: id.into(), name: name.into(), mass_kg: sheet.mass_kg.unwrap_or(0.0), wll_kg: None };
    let mut model = bumper(&new, on)?;
    model.brand = brand.into();
    // Un trait perdu loin du cadre fausserait tout.
    let size = sheet.size.filter(|s| [s.rear - s.front, s.width].iter().all(|v| (50.0..5000.0).contains(v)) && (-5000.0..5000.0).contains(&s.front));
    if let Some(s) = size {
        // Ses pions restent en face de l'enceinte, quitte à l'allonger jusqu'à eux.
        const EDGE: f64 = 10.0;
        let half = model.depth / 2.0;
        let pins = [model.pins.front_from_front_mm - half, half - model.pins.rear_from_rear_mm];
        let front = s.front.min(pins[0].min(pins[1]) - EDGE);
        let rear = s.rear.max(pins[0].max(pins[1]) + EDGE);
        (model.depth, model.width, model.offset_mm) = (mm(rear - front), Some(mm(s.width)), mm((front + rear) / 2.0));
        (model.pins.front_from_front_mm, model.pins.rear_from_rear_mm) = (mm(pins[0] - front), mm(rear - pins[1]));
    }
    // Le dessous du bumper flotte un peu au-dessus de l'enceinte.
    let place = |[x, y]: [f64; 2]| [mm(x), mm(y - model.speaker_gap_mm)];
    let mut pickups: Vec<[f64; 2]> = Vec::new();
    for p in sheet.pickups.iter().map(|p| place(*p)) {
        if !pickups.iter().any(|q| (p[0] - q[0]).abs() < 1.0 && (p[1] - q[1]).abs() < 1.0) {
            pickups.push(p);
        }
    }
    let cg = sheet.cg.map(place);
    // Sans masse, il ne pèse rien dans le calcul.
    model.cad = model.cad.filter(|_| sheet.mass_kg.is_some());
    let top = size.map(|s| place([0.0, s.top])[1]);
    if let Some(cad) = &mut model.cad {
        cad.y_offset_mm = model.depth / 2.0 - model.offset_mm;
        cad.cg_mm = cg.map_or([0.0, model.depth / 2.0, cad.cg_mm[2]], |[x, y]| [0.0, x + cad.y_offset_mm, y + cad.z_offset_mm]);
    }
    // Jamais moins haut que ses pions et ses trous de liaison.
    model.height = top.map_or(model.height, |t| t.clamp(model.pins.height_from_bottom_mm.max(50.0) + 10.0, 1000.0));
    if pickups.is_empty() {
        // Ceux proposés restent dans l'épaisseur du cadre.
        let y = mm(0.75 * model.height);
        model.rigging.shackle_holes.iter_mut().for_each(|p| p[1] = y);
    } else {
        pickups.sort_by(|a, b| a[0].total_cmp(&b[0]));
        model.rigging.shackle_holes = pickups;
    }
    let also = others.iter().filter(|o| model.check_closure(&o.rigging()).is_ok());
    let also: Vec<_> = also.map(|o| BumperCompatibility { speaker_model_id: o.id.clone(), flown: true, stacked: true }).collect();
    model.compatible_speakers.extend(also);
    model.check()?;
    Ok(model)
}

/// Une barre dont les pattes tombent dans les trous de liaison de ce bumper.
pub fn bumper_bar(new: &NewBar, on: &BumperModel) -> Result<BumperBarModel, String> {
    const PITCH: f64 = 70.0;
    const END: f64 = 40.0;
    const LEGS: f64 = -100.0;
    let by_x = |a: &&[f64; 2], b: &&[f64; 2]| a[0].total_cmp(&b[0]);
    let links = &on.rigging.bar_link_holes;
    let (Some(first), Some(last)) = (links.iter().min_by(by_x), links.iter().max_by(by_x)) else {
        return Err(format!("« {} » n'a pas de trou de liaison : ajoute-lui-en deux d'abord", on.name));
    };
    let half = (last[0] - first[0]) / 2.0;
    if half < 10.0 {
        return Err(format!("« {} » n'a qu'un trou de liaison : il en faut deux", on.name));
    }
    // Les pattes ne sont pas au milieu : la barre déporte l'accroche.
    let middle = -(0.2 * new.length).round();
    let reach = new.length / 2.0 - END;
    if reach < half - middle {
        return Err(format!("barre trop courte pour « {} » : il faut au moins {:.0} mm", on.name, ((half + END) / 0.3).ceil()));
    }
    let count = (reach / PITCH).floor() as i32;
    let model = BumperBarModel {
        id: new.id.clone(),
        name: new.name.trim().into(),
        brand: on.brand.clone(),
        geometry: BumperBarGeometry {
            pickup_holes: (-count..=count).map(|i| [f64::from(i) * PITCH, 0.0]).collect(),
            link_pins: [[middle - half, LEGS], [middle + half, LEGS + last[1] - first[1]]],
            wll_kg: new.wll_kg,
        },
        // C'est le bumper qui nomme sa barre.
        compatible_bumpers: vec![],
        mass: Some(BumperBarMass { mass_kg: new.mass_kg, cg_mm: [0.0, -20.0] }),
        to_confirm: true,
    };
    model.check()?;
    Ok(model)
}
