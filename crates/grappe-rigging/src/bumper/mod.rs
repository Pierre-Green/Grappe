//! Domaine "bumper" (capotage) : modèle persisté — compatibilité déclarée par
//! enceinte et par compartiment (`model`) — et géométrie dérivée — silhouette,
//! pions (`geometry`), trous d'accroche et montages de barre (`rigging`). La barre de déport associée
//! (SA303-BUMPER-BAR) vit ici aussi (`bumper_bar`) ; `BumperModel::bar` dit
//! laquelle s'applique. `check` : bornes de saisie et montages possibles.

mod bumper_bar;
mod check;
mod geometry;
mod model;
mod rigging;

pub use bumper_bar::{BumperBarCompatibility, BumperBarMass, BumperBarModel};
pub use check::{bar_fits, bar_outline, bumper_fits, BarFit, BumperFit};
pub use geometry::{bumper_outline_top, bumper_pin_points};
pub use model::{BumperCad, BumperCompatibility, BumperModel, BumperPins, BumperRearBar};
pub use rigging::{
    bar_mounts, bar_outline_local, BarMount, BumperBarGeometry, BumperRigging,
};
