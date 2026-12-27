//! Domaine "enceinte" (brief §3) : description physique persistée
//! (`model`), géométrie dérivée — trous fixes, couronne, silhouette —
//! (`geometry`), bornes de saisie et jonction de deux modèles (`check`), et rapport de
//! cohérence affiché par l'éditeur (`report`). Jamais de statique
//! (forces, tensions) ici : ça vit dans `crate::cluster` et `crate::pull_back`.

mod check;
mod geometry;
mod model;
mod report;

pub use check::{check_joint, fit_rear_bar, named, neighbours, within, Neighbour};
pub use geometry::{
    check_rear_bar, speaker_outline, BarInconsistency, BarWarning, CrownRow, JointOffset,
    SpeakerGeometry, BAR_FIT_TOLERANCE_MM,
};
pub use model::{
    BarHole, BarHoles, BelowCompatibility, Crown, Hinge, PinSpec, PlateSpec, PolarHole, RearBar,
    RiggedSpeaker, RiggingHardware, SpeakerMechanicalModel, SplayRange,
};
pub use report::{
    geometry_report, CrownHoleReport, GeometryInconsistency, SpeakerGeometryReport,
    LEVER_TOLERANCE_MM,
};
