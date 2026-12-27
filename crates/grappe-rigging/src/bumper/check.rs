//! Ce qu'une pièce d'accroche doit respecter pour s'enregistrer, et ce que donne son
//! montage. Comme pour une enceinte, une pièce en cours de saisie s'enregistre même si
//! ses cotes ne ferment pas ; le calcul, lui, la refuse.

use super::{bar_mounts, bar_outline_local, BarMount, BumperBarModel, BumperModel};
use crate::speaker::{named, within, SpeakerGeometry, RiggedSpeaker};
use crate::vector::Vec2;
use serde::Serialize;

/// Au-delà, la goupille n'entre pas, même en forçant.
const PIN_LIMIT_MM: f64 = 2.0;

fn holes(what: &str, holes: &[[f64; 2]]) -> Result<(), String> {
    holes.iter().flatten().try_for_each(|&v| within(what, v, -10_000.0, 10_000.0))?;
    for (i, a) in holes.iter().enumerate() {
        if holes[..i].iter().any(|b| (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01) {
            return Err(format!("{what} : deux trous sont au même endroit ({} ; {})", a[0], a[1]));
        }
    }
    Ok(())
}

impl BumperModel {
    pub fn check(&self) -> Result<(), String> {
        named(&self.name)?;
        within("profondeur", self.depth, 50.0, 10_000.0)?;
        within("hauteur", self.height, 10.0, 2000.0)?;
        within("largeur", self.width.unwrap_or(1000.0), 10.0, 10_000.0)?;
        within("recul", self.offset_mm, -10_000.0, 10_000.0)?;
        within("pion avant", self.pins.front_from_front_mm, 0.0, self.depth)?;
        within("pion arrière", self.pins.rear_from_rear_mm, 0.0, self.depth)?;
        within("hauteur des pions", self.pins.height_from_bottom_mm, 0.0, self.height)?;
        within("bielle de pivot", self.pivot_bar_usable_length_mm, 1.0, 2000.0)?;
        within("jour sous le bumper", self.speaker_gap_mm, 0.0, 500.0)?;
        for (i, bar) in self.rear_bars.iter().enumerate() {
            within("inclinaison de barre arrière", bar.tilt_deg, -90.0, 90.0)?;
            within("trou haut de barre arrière", bar.top_hole_along_mm, 1.0, 5000.0)?;
            within("trou haut de barre arrière", bar.top_hole_lateral_mm, -1000.0, 1000.0)?;
            if self.rear_bars[..i].iter().any(|b| b.tilt_deg == bar.tilt_deg) {
                return Err(format!("deux barres arrière sont inclinées à {}°", bar.tilt_deg));
            }
        }
        holes("trous de manille", &self.rigging.shackle_holes)?;
        holes("trous de liaison", &self.rigging.bar_link_holes)?;
        if let Some(wll) = self.rigging.wll_kg {
            within("CMU par point", wll, 1.0, 100_000.0)?;
        }
        if let Some(cad) = &self.cad {
            within("masse", cad.mass_kg, 0.0, 5000.0)?;
        }
        Ok(())
    }

    /// Écart entre les deux goupilles hautes telles que les placent la bielle et la
    /// barre arrière montées sur cette enceinte, et l'entraxe des pions du plan. `None` :
    /// pas de barre arrière à 0°, celle du vol.
    pub fn closure(&self, speaker: &RiggedSpeaker) -> Option<Vec2> {
        let geo = SpeakerGeometry::compute(&speaker.mechanical);
        let bar = self.rear_bar_at_tilt(0.0)?;
        let link_top = geo.ht + Vec2::new(0.0, self.pivot_bar_usable_length_mm);
        let along = (geo.anchor_local - geo.latch_local).normalize();
        let front = Vec2::new(-along.y, along.x);
        let bar_top = geo.anchor_local + along * bar.top_hole_along_mm + front * bar.top_hole_lateral_mm;
        let declared = self.depth - self.pins.front_from_front_mm - self.pins.rear_from_rear_mm;
        Some(bar_top - link_top - Vec2::new(declared, 0.0))
    }

    /// Le bumper se goupille-t-il sur cette enceinte, en vol ?
    pub fn check_closure(&self, speaker: &RiggedSpeaker) -> Result<(), String> {
        match self.closure(speaker).map(Vec2::norm) {
            Some(gap) if gap > PIN_LIMIT_MM => Err(format!(
                "« {} » ne se goupille pas sur « {} » : il manque {gap:.1} mm entre la bielle, la barre arrière et les pions. Prends un autre bumper, ou réimporte-les ensemble",
                self.name, speaker.name
            )),
            _ => Ok(()),
        }
    }
}

impl BumperBarModel {
    pub fn check(&self) -> Result<(), String> {
        named(&self.name)?;
        let g = &self.geometry;
        if g.pickup_holes.is_empty() {
            return Err("il faut au moins un trou de levage".into());
        }
        holes("trous de levage", &g.pickup_holes)?;
        holes("pattes", &g.link_pins)?;
        within("CMU par point", g.wll_kg, 1.0, 100_000.0)?;
        self.mass.map_or(Ok(()), |m| within("masse", m.mass_kg, 0.0, 5000.0))
    }
}

/// Le bumper sur une enceinte qu'il accepte.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BumperFit {
    pub bumper_id: String,
    pub bumper_name: String,
    pub speaker_id: String,
    pub speaker_name: String,
    pub flown: bool,
    pub stacked: bool,
    /// `None` : en stack seulement, ou pas de barre arrière à 0°.
    pub gap_mm: Option<f64>,
    /// Pourquoi il ne se monte pas en vol.
    pub problem: Option<String>,
}

/// Une barre de déport sur un bumper.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BarFit {
    pub bumper_id: String,
    pub bar_id: String,
    /// Le bumper se sert de cette barre.
    pub used: bool,
    pub mounts: Vec<BarMount>,
}

/// Les enceintes que ces bumpers acceptent.
pub fn bumper_fits(bumpers: &[BumperModel], speakers: &[RiggedSpeaker]) -> Vec<BumperFit> {
    let fit = |bumper: &BumperModel, s: &RiggedSpeaker| {
        let [flown, stacked] = [true, false].map(|f| bumper.accepts(s, f));
        let problem = match bumper.rear_bar_at_tilt(0.0) {
            _ if !flown => None,
            None => Some("il manque une barre arrière à 0°".to_string()),
            Some(_) => bumper.check_closure(s).err(),
        };
        (flown || stacked).then(|| BumperFit {
            bumper_id: bumper.id.clone(),
            bumper_name: bumper.name.clone(),
            speaker_id: s.id.clone(),
            speaker_name: s.name.clone(),
            flown,
            stacked,
            gap_mm: bumper.closure(s).filter(|_| flown).map(Vec2::norm),
            problem,
        })
    };
    bumpers.iter().flat_map(|b| speakers.iter().filter_map(move |s| fit(b, s))).collect()
}

/// Chaque barre sur chaque bumper : comment elle s'y goupille.
pub fn bar_fits(bumpers: &[BumperModel], bars: &[BumperBarModel]) -> Vec<BarFit> {
    let pair = |bumper: &BumperModel, bar: &BumperBarModel| BarFit {
        bumper_id: bumper.id.clone(),
        bar_id: bar.id.clone(),
        used: bumper.bar(bars).is_some_and(|b| b.id == bar.id),
        mounts: bar_mounts(&bumper.rigging, &bar.geometry),
    };
    bumpers.iter().flat_map(|b| bars.iter().map(move |bar| pair(b, bar))).collect()
}

/// Contour de la barre, pour la dessiner seule.
pub fn bar_outline(bar: &BumperBarModel) -> Vec<[f64; 2]> {
    bar_outline_local(&bar.geometry)
}
