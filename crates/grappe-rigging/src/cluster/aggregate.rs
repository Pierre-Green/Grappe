//! Agrégat des pires cas sur toutes les configurations (brief §9) : fait
//! tourner `super::solver::compute_cluster` pour chaque cluster, bucket les
//! joints obtenus par compartiment, et applique `worst_cases_selector` à
//! chaque compartiment séparément. Les grappes physiquement impossibles ne
//! sont jamais mélangées silencieusement au reste (brief §11.6).

use super::joint::JointResult;
use super::model::{Cluster, Compartment};
use super::solver::compute_cluster;
use super::worst_cases_selector::{select_block_a, select_block_b, LoadCase};
use crate::bumper::{BumperBarModel, BumperModel};
use crate::checks::{BarCheck, JointChecks};
use crate::settings::Settings;
use crate::speaker::RiggedSpeaker;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadCaseReport {
    pub cluster_name: String,
    pub joint_number: usize,
    /// Chemins de charge distincts satisfaits par ce cas (bloc A uniquement).
    pub labels: Vec<&'static str>,
    /// Bloc B seulement : même grappe, même joint qu'un cas déjà retenu au bloc A.
    pub duplicate: bool,
    pub result: JointResult,
    /// Taux de travail du sandwich à la goupille de couronne (vol) ou, en
    /// stack, au trou du flanc chargé côté couronne.
    pub utilization_orientation: Option<f64>,
    pub utilization_pivot: Option<f64>,
    /// Sandwich aux deux goupilles de la paire. Le verrou n'était pas vérifié
    /// du tout avant, et l'ancrage l'était avec la seule résultante de
    /// couronne, donc environ un tiers de sa charge réelle : le couple qui
    /// reprend le moment de barre est plus grand que la part directe.
    pub utilization_anchor: Option<f64>,
    pub utilization_latch: Option<f64>,
    /// Le pire des cinq chemins — couronne, bielle, ancrage, verrou, flexion de
    /// barre. C'est lui qui dit si la jonction passe : regarder
    /// `utilization_orientation` seul sous-estimait la paire d'un facteur 3 et
    /// ignorait complètement la flexion.
    pub utilization_worst: f64,
    /// Barre arrière en flexion composée. Ce mode n'existait pas tant que la
    /// barre était traitée en élément à deux forces ; il gouverne sur une part
    /// des jonctions.
    pub bar_check: BarCheck,
    pub utilization_bar: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompartmentReport {
    pub block_a: Vec<LoadCaseReport>,
    pub block_b: Vec<LoadCaseReport>,
    /// Trous percés qu'aucune grappe de ce compartiment n'exploite, donc sans
    /// pire cas dans le bloc B. Ce n'est pas une erreur, mais l'enveloppe est
    /// muette sur ces angles : elle ne dimensionne rien pour eux. Les signaler
    /// plutôt que de livrer un tableau qui a l'air complet (brief §11.6).
    pub uncovered_splays_deg: Vec<f64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpossibleClusterReport {
    pub cluster_name: String,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AggregateReport {
    pub flown: CompartmentReport,
    pub stacked: CompartmentReport,
    /// Grappes exclues de l'agrégat car leur configuration est physiquement
    /// impossible (brief §11.6).
    pub impossible_clusters: Vec<ImpossibleClusterReport>,
    /// Pièces aux cotes de départ, jamais relues : ce rapport est provisoire.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub to_confirm: BTreeSet<String>,
    /// Enceintes sans goupilles ni tôles déclarées : leurs assemblages ne sont pas vérifiés.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub without_hardware: BTreeSet<String>,
}

fn load_case_report(
    case: &LoadCase,
    labels: Vec<&'static str>,
    duplicate: bool,
    safety_factor: f64,
) -> LoadCaseReport {
    let checks = JointChecks::of(&case.result, safety_factor);
    LoadCaseReport {
        cluster_name: case.cluster_name.clone(),
        joint_number: case.joint_number,
        labels,
        duplicate,
        result: case.result.clone(),
        utilization_orientation: checks.utilization_crown,
        utilization_pivot: checks.utilization_bielle,
        utilization_anchor: checks.utilization_anchor,
        utilization_latch: checks.utilization_latch,
        utilization_worst: checks.utilization_worst,
        utilization_bar: checks.utilization_bar,
        bar_check: checks.bar,
    }
}

/// Les splays sont des trous percés, pas des réels libres : un dixième de degré
/// d'écart de représentation ne doit jamais faire passer un angle pour un autre.
const SPLAY_TOLERANCE_DEG: f64 = 1e-9;

/// Tous les angles percés du parc, tous modèles confondus : c'est eux que
/// l'enveloppe doit couvrir, pas seulement ceux qui se trouvent utilisés
/// aujourd'hui. Le perçage évolue avec l'accastillage, donc il est lu sur les
/// modèles plutôt que figé ici.
fn drilled_splays(speakers: &[RiggedSpeaker]) -> Vec<f64> {
    let mut keys: Vec<i64> = speakers
        .iter()
        .flat_map(|s| s.mechanical.splay_grid.iter())
        .map(|s| (s * 10.0).round() as i64)
        .collect();
    keys.sort_unstable();
    keys.dedup();
    keys.into_iter().map(|k| k as f64 / 10.0).collect()
}

fn compartment_report(
    cases: &[LoadCase],
    safety_factor: f64,
    drilled: &[f64],
) -> CompartmentReport {
    let block_a = select_block_a(cases);
    let block_b = select_block_b(cases, &block_a);
    CompartmentReport {
        block_a: block_a
            .iter()
            .map(|b| load_case_report(&cases[b.case_index], b.labels.clone(), false, safety_factor))
            .collect(),
        block_b: block_b
            .iter()
            .map(|b| load_case_report(&cases[b.case_index], Vec::new(), b.duplicate, safety_factor))
            .collect(),
        uncovered_splays_deg: drilled
            .iter()
            .copied()
            .filter(|hole| {
                !block_b
                    .iter()
                    .any(|b| (b.splay_deg - hole).abs() < SPLAY_TOLERANCE_DEG)
            })
            .collect(),
    }
}

/// Agrégat des pires cas sur toutes les configurations, stacks séparés des
/// grappes (brief §9). Chaque grappe référence une `RiggedSpeaker` par position
/// via `speaker_model_ids` (chaîne hétérogène, résolue contre `speakers`) et
/// son `BumperModel` obligatoire via `bumper_model_id` ;
/// la barre de déport, s'il y en a une, est dérivée automatiquement du bumper
/// actif parmi `bumper_bars`. Les grappes physiquement impossibles, y compris
/// une référence de bumper introuvable (brief §11.6), sont exclues des blocs
/// et listées à part, jamais mélangées silencieusement au reste.
pub fn compute_aggregate(
    speakers: &[RiggedSpeaker],
    clusters: &[Cluster],
    settings: &Settings,
    bumpers: &[BumperModel],
    bumper_bars: &[BumperBarModel],
) -> AggregateReport {
    let drilled = drilled_splays(speakers);
    let mut flown_cases: Vec<LoadCase> = Vec::new();
    let mut stacked_cases: Vec<LoadCase> = Vec::new();
    let mut impossible_clusters: Vec<ImpossibleClusterReport> = Vec::new();
    let mut to_confirm = BTreeSet::new();
    let mut without_hardware = BTreeSet::new();

    for cluster in clusters {
        // Un bumper est obligatoire (brief §11.6) : une référence qui ne
        // pointe vers rien est une configuration impossible à signaler,
        // jamais une panique qui ferait échouer tout l'agrégat pour une
        // seule grappe mal configurée.
        let Some(bumper_model) = bumpers.iter().find(|b| b.id == cluster.bumper_model_id) else {
            impossible_clusters.push(ImpossibleClusterReport {
                cluster_name: cluster.name.clone(),
                reason: format!(
                    "Bumper \"{}\" introuvable : un bumper est obligatoire pour chaque grappe.",
                    cluster.bumper_model_id
                ),
            });
            continue;
        };

        let result = match compute_cluster(speakers, cluster, settings, bumper_model, bumper_bars) {
            Ok(result) => result,
            Err(e) => {
                impossible_clusters.push(ImpossibleClusterReport {
                    cluster_name: cluster.name.clone(),
                    reason: e.reason,
                });
                continue;
            }
        };
        to_confirm.extend(result.to_confirm.iter().cloned());
        without_hardware.extend(result.without_hardware.iter().cloned());
        let bucket = match cluster.compartment {
            Compartment::Flown => &mut flown_cases,
            Compartment::Stacked => &mut stacked_cases,
        };
        for (i, joint) in result.joints.into_iter().enumerate() {
            bucket.push(LoadCase {
                cluster_name: cluster.name.clone(),
                joint_number: i + 1,
                result: joint,
            });
        }
    }

    AggregateReport {
        to_confirm,
        without_hardware,
        impossible_clusters,
        flown: compartment_report(&flown_cases, settings.safety_factor, &drilled),
        stacked: compartment_report(&stacked_cases, settings.safety_factor, &drilled),
    }
}
