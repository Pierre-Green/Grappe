//! La fiche complète d'une enceinte : ce que chaque domaine en sait, réuni sous un même
//! identifiant. La statique n'en reçoit que sa part (`SpeakerModel::rigging`), la
//! prédiction que la sienne (`SpeakerModel::acoustics`).

use grappe_acoustics::sheet::SpeakerAcousticsModel;
use grappe_acoustics::wst::{self, WstInputs, WstReport, WstSpeaker};
use grappe_rigging::attachment::Attachments;
use grappe_rigging::cluster::front_gap_mm;
use grappe_rigging::speaker::{named, within, BelowCompatibility, RiggedSpeaker, SpeakerMechanicalModel};
use serde::{Deserialize, Serialize};

/// Largeur des fiches écrites avant que ce champ existe : la SA303 était alors la
/// seule enceinte. Lecture d'anciens fichiers seulement, et pour le dessin.
fn legacy_width() -> f64 {
    1200.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerModel {
    pub id: String,
    pub name: String,
    /// Marque, pour ranger la bibliothèque. Vide : sans marque.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub brand: String,
    /// Largeur hors tout, mm. La statique est plane et ne s'en sert pas : elle ne
    /// sert qu'à dessiner la caisse en 3D.
    #[serde(default = "legacy_width")]
    pub width: f64,
    #[serde(flatten)]
    pub mechanical: SpeakerMechanicalModel,
    pub acoustics: SpeakerAcousticsModel,
    /// Enceintes accrochables directement sous celle-ci (voir
    /// `BelowCompatibility`). Vide : rien ne peut être accroché dessous, donc
    /// cette enceinte ne peut être qu'en bas de chaîne.
    pub compatible_below: Vec<BelowCompatibility>,
    /// Ce que la pièce présente en haut et en bas (voir `attachment`). Une paire
    /// déclarée dans `compatible_below` l'emporte. `None` : seules les paires comptent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Attachments>,
    /// Étiquettes pour ranger et filtrer, comme une gamme. Sans effet sur ce qui
    /// se monte.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Créée de zéro, avec des cotes de départ que personne n'a encore relues : une
    /// charge calculée avec elle est provisoire.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub to_confirm: bool,
}

impl SpeakerModel {
    pub fn check(&self) -> Result<(), String> {
        named(&self.name)?;
        within("largeur", self.width, 50.0, 5000.0)?;
        self.mechanical.check()?;
        self.acoustics.check()
    }

    /// Ce que la statique en voit.
    pub fn rigging(&self) -> RiggedSpeaker {
        RiggedSpeaker {
            id: self.id.clone(),
            name: self.name.clone(),
            mechanical: self.mechanical.clone(),
            compatible_below: self.compatible_below.clone(),
            attachments: self.attachments.clone(),
            to_confirm: self.to_confirm,
        }
    }
}

/// Ce que la statique voit de ces fiches.
pub fn rigging(speakers: &[SpeakerModel]) -> Vec<RiggedSpeaker> {
    speakers.iter().map(SpeakerModel::rigging).collect()
}

/// Critères de line source. Avec une enceinte, le jour en façade vient de la façon dont
/// deux de ses caisses s'assemblent, angle par angle.
pub fn wst_report(inputs: &WstInputs, speaker: Option<&SpeakerModel>) -> WstReport {
    let Some(speaker) = speaker else { return wst::wst_report(inputs, None) };
    let gap = |splay_deg| front_gap_mm(&speaker.mechanical, splay_deg);
    let height_mm = speaker.mechanical.height;
    wst::wst_report(inputs, Some(&WstSpeaker { acoustics: &speaker.acoustics, height_mm, front_gap_mm: &gap }))
}
