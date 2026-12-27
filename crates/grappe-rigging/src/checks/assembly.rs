//! Taux de travail d'un assemblage : une jonction, l'accrochage du bumper, puis
//! la grappe entière. C'est le seul endroit où les chemins de charge sont
//! réunis : l'agrégat, l'export d'audit et la vue 3D lisent les mêmes nombres.

use super::{check_bar, utilization, BarCheck, SandwichSpec};
use crate::cluster::{BumperView, ClusterResult, JointResult};
use serde::Serialize;

/// Les cinq chemins de charge d'une jonction, chacun rapporté à son admissible.
/// Rendus séparément et non fondus en un seul taux : savoir *lequel* gouverne
/// est l'information qui dit quoi renforcer.
/// Les cinq chemins de charge d'une jonction, chacun rapporté à son admissible.
/// Rendus séparément et non fondus en un seul taux : savoir *lequel* gouverne
/// est l'information qui dit quoi renforcer. `None` : les goupilles et les tôles d'une
/// des deux enceintes ne sont pas connues, ce chemin n'est pas vérifié.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JointChecks {
    /// Sandwich à la goupille de couronne.
    pub utilization_crown: Option<f64>,
    /// Sandwich aux goupilles de bielle.
    pub utilization_bielle: Option<f64>,
    pub utilization_anchor: Option<f64>,
    pub utilization_latch: Option<f64>,
    /// Flexion composée de la barre arrière.
    pub utilization_bar: f64,
    /// Le pire des chemins vérifiés.
    pub utilization_worst: f64,
    /// Nom du chemin qui gouverne, pour n'avoir pas à recomparer cinq nombres.
    pub governing_path: &'static str,
    /// Détail par section de la barre, avec la section la plus sollicitée.
    pub bar: BarCheck,
}

impl JointChecks {
    /// La couronne et la barre sont celles de l'enceinte du haut. La bielle, l'ancrage et
    /// le verrou prennent aussi les flancs de celle du bas : quand les deux modèles
    /// diffèrent, le pire des deux compte.
    pub fn of(joint: &JointResult, safety_factor: f64) -> Self {
        let bar = check_bar(
            &joint.rear_bar,
            joint.row,
            &joint.bar_loads(),
            safety_factor,
            Some(joint.rear_face_x),
            Some(joint.bar_rear_edge_max_x),
        );
        let [upper, lower] = joint.hardware.map(|h| h.map(|h| SandwichSpec::new(&h, safety_factor)));
        let both = |force_n: f64| Some(utilization(force_n, &upper?).max(utilization(force_n, &lower?)));
        let utilization_crown = upper.map(|spec| utilization(joint.f_orientation_n, &spec));
        let utilization_bielle = both(joint.f_pivot_n);
        let utilization_anchor = both(joint.f_anchor_n);
        let utilization_latch = both(joint.f_latch_n);
        let utilization_bar = bar.utilization();

        let (governing_path, utilization_worst) = worst([
            ("couronne", utilization_crown),
            ("bielle", utilization_bielle),
            ("ancrage", utilization_anchor),
            ("verrou", utilization_latch),
            ("flexion de barre", Some(utilization_bar)),
        ])
        .expect("la flexion de barre est toujours connue");

        Self {
            utilization_crown,
            utilization_bielle,
            utilization_anchor,
            utilization_latch,
            utilization_bar,
            utilization_worst,
            governing_path,
            bar,
        }
    }
}

/// Le pire des chemins connus, avec son nom.
fn worst<const N: usize>(paths: [(&'static str, Option<f64>); N]) -> Option<(&'static str, f64)> {
    paths.into_iter().filter_map(|(name, u)| Some((name, u?))).max_by(|(_, a), (_, b)| a.total_cmp(b))
}

/// Les chemins de charge de l'accrochage du bumper, chacun rapporté à son
/// admissible — le pendant de [`JointChecks`] pour la liaison qui porte la
/// grappe entière.
///
/// Sans eux le document se contredisait : il vérifiait les cinq chemins de
/// chaque jonction, mais pas ceux qui reprennent *tout* ce qui pend. Un
/// relecteur pouvait lire un coefficient de sécurité de grappe sans savoir si
/// les pions du bumper tenaient.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BumperChecks {
    /// Sandwich au pion avant du bumper.
    /// Celui de la charnière, donc l'arrière pour une grappe qui tourne sur l'arrière.
    pub utilization_front_pin: Option<f64>,
    /// Sandwich au pion arrière.
    pub utilization_rear_pin: Option<f64>,
    /// Sandwich à l'ancrage et au verrou où la barre du bumper est boulonnée.
    /// `None` aussi en stack : le bumper y est goupillé sans barre.
    pub utilization_bar_anchor: Option<f64>,
    pub utilization_bar_latch: Option<f64>,
    pub utilization_worst: f64,
    /// Nom du chemin qui gouverne, ou `None` si rien n'est renseigné.
    pub governing_path: Option<&'static str>,
}

impl BumperChecks {
    /// Le bumper n'a pas de goupilles à lui : il se monte avec celles de l'enceinte qu'il
    /// touche.
    pub fn of(view: &BumperView, safety_factor: f64) -> Self {
        let spec = view.hardware.map(|h| SandwichSpec::new(&h, safety_factor));
        let at = |force_n: Option<f64>| Some(utilization(force_n?, &spec?));
        let utilization_front_pin = at(view.pivot_force_n);
        let utilization_rear_pin = at(view.orientation_force_n);
        let utilization_bar_anchor = at(view.f_pair_anchor_n);
        let utilization_bar_latch = at(view.f_pair_latch_n);
        // Une grappe qui tourne sur l'arrière a sa charnière derrière.
        let hinge_behind = view.pivot_point_global.zip(view.orientation_point_global).is_some_and(|(hinge, bar)| hinge.x > bar.x);
        let (hinge_pin, bar_pin) = if hinge_behind { ("pion arrière", "pion avant") } else { ("pion avant", "pion arrière") };
        let governing = worst([
            (hinge_pin, utilization_front_pin),
            (bar_pin, utilization_rear_pin),
            ("ancrage barre bumper", utilization_bar_anchor),
            ("verrou barre bumper", utilization_bar_latch),
        ]);

        Self {
            utilization_front_pin,
            utilization_rear_pin,
            utilization_bar_anchor,
            utilization_bar_latch,
            utilization_worst: governing.map_or(0.0, |(_, u)| u),
            governing_path: governing.map(|(name, _)| name),
        }
    }
}

/// Tous les chemins de charge d'une grappe résolue.
pub struct ClusterChecks {
    /// Un par jonction, même ordre que `ClusterResult::joints`.
    pub joints: Vec<JointChecks>,
    pub bumper: BumperChecks,
    /// Le pire taux, jonctions **et** accrochage du bumper.
    pub utilization_worst: f64,
    /// Où est ce pire taux, à lire tel quel : « couronne J3 ».
    pub governing: String,
}

impl ClusterChecks {
    pub fn of(result: &ClusterResult, safety_factor: f64) -> Self {
        let joints: Vec<_> = result.joints.iter().map(|j| JointChecks::of(j, safety_factor)).collect();
        let bumper = BumperChecks::of(&result.bumper_view, safety_factor);
        let mut utilization_worst = bumper.utilization_worst;
        let mut governing = match bumper.governing_path {
            Some(path) => format!("bumper, {path}"),
            None => String::new(),
        };
        for (i, joint) in joints.iter().enumerate() {
            if joint.utilization_worst > utilization_worst {
                utilization_worst = joint.utilization_worst;
                governing = format!("jonction J{}, {}", i + 1, joint.governing_path);
            }
        }
        Self { joints, bumper, utilization_worst, governing }
    }
}
