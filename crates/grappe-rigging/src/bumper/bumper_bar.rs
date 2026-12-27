//! Barre de déport (SA303-BUMPER-BAR ou équivalent) : composant d'équipement
//! à part entière, jamais lié à une grappe directement — c'est le bumper
//! actif qui détermine quelle barre s'applique (`compatible_bumpers`), voir
//! `crate::cluster::solver`. Ses trous d'accroche sont cotés un par un
//! (`BumperBarGeometry`), arc compris.

use serde::{Deserialize, Serialize};

/// Une barre livrée nomme les bumpers qui s'en servent. Un bumper peut aussi nommer
/// lui-même la sienne (`BumperModel::bumper_bar_id`), et l'emporte alors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BumperBarCompatibility {
    pub bumper_model_id: String,
}

/// SA303-BUMPER-BAR (ou équivalent) : composant d'équipement à part entière.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BumperBarModel {
    pub id: String,
    pub name: String,
    /// Son constructeur. Vide : inconnu.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub brand: String,
    /// Trous d'accroche et pattes de liaison, repère barre.
    pub geometry: super::BumperBarGeometry,
    pub compatible_bumpers: Vec<BumperBarCompatibility>,
    /// Masse et CG de la barre seule. `None` : barre sans masse.
    #[serde(default)]
    pub mass: Option<BumperBarMass>,
    /// Créée de zéro, avec des cotes de départ que personne n'a encore relues : une
    /// charge calculée avec elle est provisoire.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub to_confirm: bool,
}

/// Bilan de masse de la barre de déport, relevé dans Fusion.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BumperBarMass {
    pub mass_kg: f64,
    /// CG, repère barre (`BumperBarGeometry`), mm. Le CAO le donne monté :
    /// Y = 599,523, Z = 103,663 sur le montage AR 258 (non retourné). Les
    /// pattes (y = −133) se goupillent dans les trous de liaison (60 au-dessus
    /// du dessous du bumper, Z = 0) : translation verticale 193, d'où
    /// x = 599,523 − 351 − 258, y = 103,663 + 60 − 193 dans le repère barre.
    pub cg_mm: [f64; 2],
}
