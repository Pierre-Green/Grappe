//! Rigging : la géométrie des pièces qui s'accrochent et la statique des grappes.
//!
//! Ce crate ne connaît ni le son, ni les fichiers, ni l'interface. Une enceinte n'y est que
//! ce qui la tient et ce qu'elle pèse (`speaker::RiggedSpeaker`). Repère : 2D, en mm,
//! x vers l'arrière, y vers le haut.
//!
//! - `speaker`, `bumper`, `attachment` : les pièces et ce qui se monte sur quoi ;
//! - `cluster`, `pull_back` : la chaîne d'enceintes et ses efforts ;
//! - `checks` : les taux de travail des liaisons ;
//! - `settings` : coefficients de calcul ;
//! - `ansys`, `frame`, `export` : ce qu'on donne à relire hors du logiciel.

pub mod ansys;
pub mod attachment;
pub mod bumper;
pub mod checks;
pub mod cluster;
pub mod export;
pub mod frame;
pub mod pull_back;
pub mod settings;
pub mod speaker;
pub mod vector;

pub use cluster::{
    compute_aggregate, compute_cluster, AggregateReport, BumperView, ClusterResult,
    CompartmentReport, ImpossibleClusterReport, ImpossibleConfiguration, LoadCaseReport,
};
