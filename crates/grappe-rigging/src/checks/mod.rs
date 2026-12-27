//! Vérifications mécaniques (brief §6), un fichier par famille : la barre en
//! flexion (`bar`), le sandwich flancs/barre (`sandwich`), et leur réunion pour
//! une jonction ou une grappe (`assembly`).

mod assembly;
mod bar;
mod sandwich;

pub use assembly::{BumperChecks, ClusterChecks, JointChecks};
pub use bar::{
    check_bar, BarCheck, BarGeometryWarning, BarLoads, BarProfilePoint, BarSectionCheck,
    BarTearOutCheck, MOMENT_CONTINUITY_TOLERANCE_NMM, PROFILE_SAMPLE_MM, SWEEP_STEP_MM,
};
pub use sandwich::{utilization, utilization_breakdown, SandwichSpec, UtilizationBreakdown};
