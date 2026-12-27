//! Bumper de capotage : posé sur l'enceinte du haut en vol, ou sous
//! l'enceinte du bas en stack. Sa compatibilité est déclarée par enceinte et
//! par compartiment (un bumper peut être prévu pour le vol sans être posable
//! au sol, ou l'inverse).

use super::BumperBarModel;
use crate::attachment::Attachments;
use crate::speaker::RiggedSpeaker;
use serde::{Deserialize, Serialize};

/// Un bumper est utilisable sur une enceinte donnée, éventuellement seulement
/// dans un des deux compartiments (ex. un bumper prévu pour le vol mais pas
/// posable au sol).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BumperCompatibility {
    pub speaker_model_id: String,
    pub flown: bool,
    pub stacked: bool,
}

/// Position des deux pions qui goupillent le bumper à l'enceinte de référence.
///
/// Cotée **depuis les bords du bumper**, comme sur le plan : l'avant pour le
/// pion avant, l'arrière pour le pion arrière. C'est du perçage déclaré, pas
/// une construction — les déduire de la quincaillerie de l'enceinte donnerait
/// deux points qui ne sont pas ceux-là, et qui bougeraient avec le modèle
/// d'enceinte monté dessous.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BumperPins {
    /// Recul du pion avant depuis la face avant du bumper, mm.
    pub front_from_front_mm: f64,
    /// Avancée du pion arrière depuis la face arrière du bumper, mm.
    pub rear_from_rear_mm: f64,
    /// Hauteur des deux pions au-dessus du dessous du bumper, mm. Les deux sont
    /// sur la même ligne : c'est un perçage de flanc, traversant.
    ///
    /// **Cote de dessin, et de stack.** En vol, elle ne place plus rien : le
    /// bumper y est calé par sa bielle et par sa barre, qui sont les deux
    /// liaisons réelles. Elle est relevée au mm près là où la fermeture
    /// géométrique se joue au centième — la garder pour placer le pion avant
    /// désalignait le trou haut de la barre de 6,3 mm.
    pub height_from_bottom_mm: f64,
}

/// Barre arrière du bumper : elle descend du trou haut percé dans le bumper et
/// se boulonne au caisson de référence par sa paire ancrage/verrou, exactement
/// comme la barre arrière d'une jonction. C'est elle qui verrouille l'assiette,
/// donc c'est son bras qui fixe ce que la paire encaisse.
///
/// Elle existe en plusieurs longueurs, une par inclinaison — c'est ainsi qu'on
/// penche la première tête en stack. La barre montée en vol est celle à 0°.
///
/// Seul le trou haut est coté ici, et **depuis l'ancrage** : c'est le bras
/// utile, le seul que la statique demande. Les bouts de la barre ne changent
/// rien aux efforts ; les coter obligerait à déclarer une longueur et un calage
/// d'origine qui ne servent qu'au dessin.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BumperRearBar {
    /// Inclinaison de la barre **par rapport au bumper**, degrés. 0° en vol.
    pub tilt_deg: f64,
    /// Abscisse du trou haut depuis l'ancrage, le long de l'axe de la paire
    /// (ancrage → trou haut), mm.
    pub top_hole_along_mm: f64,
    /// Déport du trou haut en travers de ce même axe, mm, positif **vers
    /// l'avant** du caisson — même convention que `crown_inner` sur la barre de
    /// jonction, qui n'est pas non plus sur l'axe.
    pub top_hole_lateral_mm: f64,
}

/// Bumper de capotage, posé sur l'enceinte du haut en vol ou sous l'enceinte
/// du bas en stack. En vol, il s'accroche par ses trous de manille, ou par la
/// barre de déport goupillée dans ses trous de liaison.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BumperModel {
    pub id: String,
    pub name: String,
    /// Son constructeur. Vide : inconnu.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub brand: String,
    /// Profondeur avant-arrière du bumper, mm.
    pub depth: f64,
    /// Largeur, mm, pour le dessin. `None` : inconnue, il prend celle de l'enceinte.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// Recul de son milieu derrière celui de l'enceinte, mm. Il ne déplace que son contour et ses
    /// pions, cotés depuis ses bords : les trous se cotent depuis le milieu de l'enceinte.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offset_mm: f64,
    /// Épaisseur du bumper, mm.
    pub height: f64,
    /// Perçage des deux pions, coté depuis les bords du bumper.
    pub pins: BumperPins,
    /// Longueur **utile** de la bielle de pivot avant, mm : entraxe entre sa
    /// goupille basse (la charnière haute du caisson, `SpeakerGeometry::ht`) et
    /// sa goupille haute, dans le bumper.
    ///
    /// C'est elle qui place le bumper en vol, avec le trou haut de la barre
    /// arrière. Les deux ensemble ferment la géométrie : l'écart entre les deux
    /// goupilles hautes doit retomber sur l'entraxe des pions du plan, et il y
    /// retombe à 2 µm sur la SA303. Placer le bumper à `height_from_bottom_mm`
    /// ne fermait pas — 6,3 mm d'écart, parce que cette cote-là est arrondie.
    /// Vérifié par `BumperModel::closure`.
    pub pivot_bar_usable_length_mm: f64,
    /// Jour entre le dessous du bumper et le dessus de l'enceinte du haut en
    /// vol, mm. Relevé dans le modèle CAO (3,72 mm sur la SA303) : les
    /// alésages de l'enceinte y sont tous 3,72 mm plus bas que si le bumper
    /// était posé dessus. 0 par défaut.
    #[serde(default)]
    pub speaker_gap_mm: f64,
    /// Barres arrière disponibles, une par inclinaison.
    pub rear_bars: Vec<BumperRearBar>,
    /// Trous de manille et trous de liaison de la barre de déport : les seuls
    /// points d'accroche possibles en vol.
    pub rigging: super::BumperRigging,
    pub compatible_speakers: Vec<BumperCompatibility>,
    /// Ce que la pièce présente en haut et en bas (voir `attachment`). Une paire
    /// déclarée dans `compatible_speakers` l'emporte. `None` : seules les paires comptent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Attachments>,
    /// Étiquettes pour ranger et filtrer, comme une gamme. Sans effet sur ce qui
    /// se monte.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// La barre de déport de ce bumper. `None` : celle qui le nomme dans
    /// `compatible_bumpers`, s'il y en a une.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bumper_bar_id: Option<String>,
    /// Masse, CG et repère du modèle CAO / Ansys. `None` : bumper sans masse,
    /// comme avant que le bilan de masse soit relevé — et pas d'export Ansys.
    #[serde(default)]
    pub cad: Option<BumperCad>,
    /// Créée de zéro, avec des cotes de départ que personne n'a encore relues : une
    /// charge calculée avec elle est provisoire.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub to_confirm: bool,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl BumperModel {
    /// Sa barre de déport, toujours la même quel que soit l'ordre de la liste : en
    /// changer change les charges.
    pub fn bar<'a>(&self, bars: &'a [BumperBarModel]) -> Option<&'a BumperBarModel> {
        if let Some(id) = &self.bumper_bar_id {
            return bars.iter().find(|b| &b.id == id);
        }
        let mine = |b: &&BumperBarModel| b.compatible_bumpers.iter().any(|c| c.bumper_model_id == self.id);
        bars.iter().filter(mine).min_by(|a, b| a.id.cmp(&b.id))
    }

    /// Le bumper se monte-t-il sur cette enceinte : au-dessus d'elle en vol, en
    /// dessous en stack ?
    pub fn accepts(&self, speaker: &RiggedSpeaker, flown: bool) -> bool {
        if let Some(pair) = self.compatible_speakers.iter().find(|c| c.speaker_model_id == speaker.id) {
            return if flown { pair.flown } else { pair.stacked };
        }
        let (Some(mine), Some(theirs)) = (&self.attachments, &speaker.attachments) else { return false };
        if flown { mine.accept_below(theirs, true) } else { theirs.accept_below(mine, false) }
    }
}

/// Le bumper tel que le voit le modèle Ansys : sa masse, son CG et le passage
/// du repère bumper du logiciel (origine au centre du dessous, x vers
/// l'arrière, y vers le haut) au repère CAO du STEP (X latéral, Y
/// longitudinal, Z vers le haut) :
///
/// `X = 0`, `Y = x + y_offset_mm`, `Z = y + z_offset_mm`.
///
/// Le Y du CAO croît vers l'arrière : le trou 4, à x = 33,63 mm, tombe à
/// Y = 384,63 mm, cote relevée dans Fusion — l'origine Y est donc la face avant
/// (351 = 702 / 2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BumperCad {
    /// Masse du bumper seul, kg (bilan de masse Ansys).
    pub mass_kg: f64,
    /// CG du bumper seul, repère CAO, mm (bilan de masse Ansys).
    pub cg_mm: [f64; 3],
    pub y_offset_mm: f64,
    pub z_offset_mm: f64,
    /// Demi-écartement des barres de liaison latérales, mm : abscisse X des
    /// barres droites (+X, `pivot_r`, `orientation_r`) et gauches (−X). `None` tant qu'il n'est pas relevé : les goupilles
    /// sont alors exportées à X = 0, ce qui ne change ni ΣF ni le moment
    /// autour de X (flancs symétriques).
    #[serde(default)]
    pub pin_flank_x_mm: Option<f64>,
    /// Repère vérifié contre les repères « shackle n origin » du modèle Ansys.
    /// Tant qu'il ne l'est pas, l'export le signale.
    #[serde(default)]
    pub verified: bool,
}

impl BumperCad {
    /// Repère bumper du logiciel → repère CAO, mm.
    pub fn to_cad(&self, p: crate::vector::Vec2) -> [f64; 3] {
        [0.0, p.x + self.y_offset_mm, p.y + self.z_offset_mm]
    }

    /// CG dans le repère bumper du logiciel (le X latéral est ignoré : le
    /// solveur est plan).
    pub fn cg_bumper(&self) -> crate::vector::Vec2 {
        crate::vector::Vec2::new(
            self.cg_mm[1] - self.y_offset_mm,
            self.cg_mm[2] - self.z_offset_mm,
        )
    }
}

/// Tolérance de comparaison sur l'inclinaison déclarée d'une barre arrière :
/// les valeurs du plan sont des entiers de degré, jamais des flottants à
/// rapprocher au plus près.
const TILT_MATCH_TOLERANCE_DEG: f64 = 1e-6;

impl BumperModel {
    /// Ordonnée du dessous du bumper dans le repère de l'enceinte du haut, en
    /// vol : origine du repère bumper.
    pub fn bottom_in_speaker(&self, speaker_half_height: f64) -> f64 {
        speaker_half_height + self.speaker_gap_mm
    }

    /// La barre arrière à l'inclinaison demandée, si elle est déclarée. Aucun
    /// rattrapage à la barre la plus proche : monter une barre de 10° là où le
    /// plan en demande une de 20° change l'assiette réelle de la tête, ce n'est
    /// pas au solveur d'en décider.
    pub fn rear_bar_at_tilt(&self, tilt_deg: f64) -> Option<&BumperRearBar> {
        self.rear_bars
            .iter()
            .find(|bar| (bar.tilt_deg - tilt_deg).abs() < TILT_MATCH_TOLERANCE_DEG)
    }
}
