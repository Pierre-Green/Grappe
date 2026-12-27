//! Domaine "grappe/stack" (brief §4, §5, §9) : modèle persisté (`model`),
//! cinématique d'assemblage (`kinematics`), statique d'une jonction
//! (`joint`), assemblage complet et décision du solveur pour une grappe
//! entière (`solver`), sélection des pires cas parmi les clusters
//! (`worst_cases_selector`), et agrégat de ces pires cas sur toutes les
//! configurations (`aggregate`). Sans dépendance à Tauri (brief §1) — tout le
//! calcul vit ici, le front n'affiche que.

mod aggregate;
mod joint;
mod kinematics;
mod model;
mod pair;
mod rigging;
mod solver;
mod worst_cases_selector;

pub use aggregate::{
    compute_aggregate, AggregateReport, CompartmentReport, ImpossibleClusterReport, LoadCaseReport,
};
pub use joint::{compute_joint, JointInput, JointResult};
pub use kinematics::{
    build_cluster, combined_mass_cg, front_gap_mm, phi_free_hang_with, phi_initial_free_hang,
    phi_initial_stack, weighted_cg, AttachedMass, ChainSpeaker, SpeakerInstance,
};
pub use model::{Cluster, Compartment, JointSetting, RiggingRequest, RiggingSupport};
pub use rigging::{TILT_TOLERANCE_DEG, BarMountView, LinkForceView, RiggingPointView, RiggingView};
pub use solver::{
    bumper_attached_mass, compute_cluster, single_point_tilts, BumperView, ClusterResult,
    HoleTilt, ImpossibleConfiguration,
};
pub use worst_cases_selector::{select_block_a, select_block_b, LoadCase};
