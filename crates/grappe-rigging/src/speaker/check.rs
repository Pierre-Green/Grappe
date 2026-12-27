//! Ce qu'une fiche doit respecter pour s'enregistrer, et pour se calculer.
//!
//! Deux niveaux. `SpeakerMechanicalModel::check` refuse ce qui n'a pas de sens : une masse
//! négative, une grille vide. Une fiche en cours de saisie passe par des états où ses
//! cotes ne ferment pas : elle s'enregistre, mais `check_joint` refuse alors tout
//! calcul de charge avec elle.

use super::geometry::{check_rear_bar, SpeakerGeometry};
use super::model::{BarHole, PolarHole, RiggedSpeaker, RiggingHardware, SpeakerMechanicalModel};
use crate::vector::{polar, Vec2};
use serde::Serialize;

/// Au-delà, la goupille n'entre pas, même en forçant.
const PIN_LIMIT_MM: f64 = 2.0;

/// Une valeur et ses bornes, pour un message qui la nomme.
pub fn within(what: &str, value: f64, low: f64, high: f64) -> Result<(), String> {
    if (low..=high).contains(&value) {
        return Ok(());
    }
    Err(format!("{what} : {value} n'est pas entre {low} et {high}"))
}

pub fn named(name: &str) -> Result<(), String> {
    if name.trim().is_empty() { Err("il manque un nom".into()) } else { Ok(()) }
}

impl SpeakerMechanicalModel {
    pub fn check(&self) -> Result<(), String> {
        let m = self;
        for (what, v) in [("hauteur", m.height), ("profondeur", m.depth)] {
            within(what, v, 50.0, 5000.0)?;
        }
        within("masse", m.mass_kg, 0.1, 2000.0)?;
        within("dièdre", m.total_vertical_angle, 0.0, 90.0)?;
        let places = [m.cg[0], m.cg[1], m.hinge.x, m.hinge.y, m.rear_face_x];
        places.iter().try_for_each(|&v| within("position", v, -5000.0, 5000.0))?;
        within("séparation au splay 0", m.hinge.joint_separation, 1.0, 5000.0)?;
        within("rayon de couronne", m.crown.radius, 1.0, 5000.0)?;
        within("retrait de couronne", m.crown.delta, 0.0, m.crown.radius - 0.5)?;
        for hole in [m.latch, m.anchor] {
            within("rayon de l'ancrage ou du verrou", hole.radius, 1.0, 5000.0)?;
            within("angle de l'ancrage ou du verrou", hole.angle_deg, -360.0, 360.0)?;
        }
        if m.splay_grid.is_empty() {
            return Err("il faut au moins un angle percé".into());
        }
        for (i, &s) in m.splay_grid.iter().enumerate() {
            within("angle percé", s, 0.0, 90.0)?;
            if m.splay_grid[..i].iter().any(|o| (o - s).abs() < 1e-9) {
                return Err(format!("l'angle {s}° est percé deux fois"));
            }
        }
        let bar = &m.rear_bar;
        within("épaisseur de barre", bar.thickness, 0.5, 200.0)?;
        within("longueur de barre", bar.length, 1.0, 5000.0)?;
        within("diamètre des trous de barre", bar.hole_diameter, 0.5, 200.0)?;
        if bar.width_profile.is_empty() {
            return Err("il manque la largeur de la barre arrière".into());
        }
        for [_, width] in &bar.width_profile {
            within("largeur de barre", *width, bar.hole_diameter + 0.1, 1000.0)?;
        }
        within("fy de la barre", bar.yield_strength, 1.0, 3000.0)?;
        within("fu de la barre", bar.ultimate_strength, bar.yield_strength, 3000.0)?;
        if let Some(RiggingHardware { pin, plate }) = &m.hardware {
            within("diamètre de goupille", pin.diameter, 1.0, 200.0)?;
            within("fu des goupilles", pin.ultimate, 1.0, 3000.0)?;
            within("section nette des goupilles", pin.net_section, 0.01, 1.0)?;
            within("épaisseur de flanc", plate.flank_thickness, 0.5, 200.0)?;
            within("épaisseur entre les flancs", plate.bar_thickness, 0.5, 200.0)?;
            within("fu des tôles", plate.ultimate, 1.0, 3000.0)?;
        }
        Ok(())
    }
}

/// Replace les trous de la barre arrière en face de ceux du caisson. La couronne et
/// l'ancrage font foi ; le verrou est ramené sur leur droite, que la barre suit.
pub fn fit_rear_bar(m: &mut SpeakerMechanicalModel) {
    let geo = SpeakerGeometry::compute(m);
    let crown = |radius: f64| polar(geo.ht, radius, geo.ha + m.crown.splay0_angle) - geo.anchor_local;
    let [outer, inner] = [crown(m.crown.radius), crown(m.crown.radius - m.crown.delta)];
    let axis = outer.normalize();
    let front = Vec2::new(-axis.y, axis.x);
    // Au micromètre, sans décimales parasites.
    let rounded = |x: f64, steps: f64| (x * steps).round() / steps;
    m.latch_offset = (geo.anchor_local - geo.latch_local).dot(axis);
    let latch = geo.anchor_local - axis * m.latch_offset - geo.ht;
    m.latch = PolarHole { radius: rounded(latch.norm(), 1e3), angle_deg: rounded(latch.y.atan2(latch.x).to_degrees(), 1e5) };
    m.latch_offset = rounded(m.latch_offset, 1e3);
    let holes = &mut m.rear_bar.holes;
    let start = holes.latch.along();
    let anchor = start + m.latch_offset;
    let at = |v: Vec2| BarHole([anchor + v.dot(axis), v.dot(front)].map(|x| rounded(x, 1e3)));
    (holes.crown_outer, holes.crown_inner) = (at(outer), at(inner));
    (holes.latch, holes.anchor) = (BarHole([start, 0.0]), BarHole([anchor, 0.0]));
}

/// La barre arrière de `upper` tombe-t-elle sur les trous de `lower` ? Rien ne le
/// garantit quand les deux enceintes sont de modèles différents.
pub fn check_joint(upper: &RiggedSpeaker, lower: &RiggedSpeaker) -> Result<(), String> {
    check_rear_bar(&upper.mechanical).map_err(|e| format!("la barre arrière de « {} » ne monte pas : {}", upper.name, e.reason))?;
    let (above, below) = (SpeakerGeometry::compute(&upper.mechanical), SpeakerGeometry::compute(&lower.mechanical));
    let crown = &upper.mechanical.crown;
    let bar = &upper.mechanical.rear_bar.holes;
    // Vue de la goupille basse de bielle, la jonction ne dépend pas du splay.
    let holes = [
        ("d'ancrage", below.anchor_local - below.ht, bar.anchor.as_vec()),
        ("de verrou", below.latch_local - below.ht, bar.latch.as_vec()),
    ];
    for (radius, crown_hole) in [(crown.radius, bar.crown_outer), (crown.radius - crown.delta, bar.crown_inner)] {
        let at = polar(Vec2::ZERO, radius, above.ha + crown.splay0_angle);
        for (name, hole, declared) in holes {
            let gap = (at - hole).norm() - (crown_hole.as_vec() - declared).norm();
            if gap.abs() > PIN_LIMIT_MM {
                return Err(format!(
                    "la barre arrière de « {} » manque le trou {name} de « {} » de {:.1} mm",
                    upper.name, lower.name, gap.abs()
                ));
            }
        }
    }
    Ok(())
}

/// Une enceinte de la bibliothèque qui se monte contre celle qu'on édite.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Neighbour {
    pub speaker_id: String,
    pub name: String,
    /// Elle se monte dessous ; sinon, dessus.
    pub below: bool,
    pub flown: bool,
    pub stacked: bool,
    /// Pourquoi la jonction ne se calcule pas.
    pub problem: Option<String>,
}

pub fn neighbours(speaker: &RiggedSpeaker, library: &[RiggedSpeaker]) -> Vec<Neighbour> {
    let mut out = Vec::new();
    for below in [true, false] {
        for other in library {
            // Elle-même : la version éditée, pas celle qui est rangée.
            let other = if other.id == speaker.id { speaker } else { other };
            let (upper, lower) = if below { (speaker, other) } else { (other, speaker) };
            let [flown, stacked] = [true, false].map(|f| upper.accept_below(lower, f).is_some());
            if flown || stacked {
                out.push(Neighbour {
                    speaker_id: other.id.clone(),
                    name: other.name.clone(),
                    below,
                    flown,
                    stacked,
                    problem: check_joint(upper, lower).err(),
                });
            }
        }
    }
    out
}
