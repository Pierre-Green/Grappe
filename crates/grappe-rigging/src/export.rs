//! Export d'audit : un JSON autoportant décrivant une sélection de grappes,
//! destiné à être relu par un tiers qui n'a pas le logiciel.
//!
//! « Autoportant » est l'exigence qui dicte la structure. Un rapport qui dirait
//! « jonction 3 : 14 kN au verrou » sans dire de quelle barre, de quelle
//! enceinte et sous quel coefficient de sécurité ne serait pas vérifiable : le
//! relecteur ne pourrait ni refaire le calcul, ni contester une cote. D'où
//! l'ordre du document — **les définitions d'abord, les résultats ensuite** —
//! et le fait que les réglages y figurent au même titre que les pièces.
//!
//! Ne sont exportés que les modèles **réellement référencés** par la sélection.
//! Livrer tout le catalogue noierait la pièce à auditer dans des modèles qui ne
//! participent pas, et laisserait croire qu'ils ont été pris en compte.
//!
//! Les grappes qui ne se résolvent pas ne sont pas silencieusement omises :
//! elles partent dans `impossible` avec leur raison. Un export où il manque
//! trois grappes sans explication est un export qu'on ne peut pas recouper avec
//! l'écran dont il sort.

use crate::bumper::{BumperBarModel, BumperModel};
use crate::checks::{BumperChecks, ClusterChecks, JointChecks};
use crate::cluster::{compute_cluster, Cluster, ClusterResult};
use crate::settings::Settings;
use crate::speaker::RiggedSpeaker;
use serde::Serialize;

/// Version du format d'export : ce document est relu hors du logiciel (solveur
/// de référence de l'audit), qui doit pouvoir dire quelle structure il lit.
/// 3 : les enceintes n'y ont plus que leur part mécanique, la seule que le calcul lise.
pub const EXPORT_SCHEMA_VERSION: u32 = 3;

/// Une grappe résolue : sa définition telle qu'enregistrée, le résultat complet
/// du solveur, et les vérifications jonction par jonction.
///
/// La définition accompagne le résultat plutôt que d'être seulement référencée :
/// c'est elle qui dit quels splays ont été retenus et quelle assiette imposée,
/// donc sans elle le résultat n'est pas reproductible.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClusterExport {
    pub definition: Cluster,
    pub result: ClusterResult,
    /// Un par jonction, même ordre que `result.joints`.
    pub joint_checks: Vec<JointChecks>,
    /// L'accrochage du bumper : pions, et paire de sa barre en vol.
    pub bumper_checks: BumperChecks,
    /// Le pire taux de la grappe, tous chemins confondus — jonctions **et**
    /// accrochage du bumper. Laisser ce dernier dehors donnait un coefficient
    /// de sécurité qui ignorait la liaison portant toute la grappe.
    pub utilization_worst: f64,
    /// Coefficient de sécurité réel de la grappe : l'inverse du pire taux. Le
    /// taux est rapporté à `R_m / sf`, donc un taux de 0,5 sous `sf = 4` veut
    /// dire qu'il reste un facteur 8 à la rupture.
    ///
    /// `None` si une enceinte n'a ni goupilles ni tôles déclarées : la grappe n'est pas
    /// vérifiée.
    pub safety_factor: Option<f64>,
    /// Le même, recalculé à `k_dyn = 1,1` au lieu du facteur dynamique des
    /// réglages. C'est la valeur qu'on compare à Soundvision, qui ne dynamise
    /// pas de la même façon — les mettre côte à côte sans le dire ferait croire
    /// à un désaccord de calcul là où il n'y a qu'un coefficient différent.
    ///
    /// Les réglages ne sont **pas** modifiés pour autant : la grappe est
    /// recalculée à part.
    pub safety_factor_static: Option<f64>,
}

/// Facteur dynamique de la comparaison Soundvision. Figé : il ne suit pas les
/// réglages, sinon les deux colonnes finiraient par dire la même chose.
pub const STATIC_COMPARISON_K_DYN: f64 = 1.1;

/// Grappe écartée du calcul, avec la raison. Jamais omise en silence.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpossibleClusterExport {
    pub id: String,
    pub name: String,
    pub reason: String,
}

/// Les pièces réellement référencées par la sélection, et elles seules.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Definitions {
    pub speakers: Vec<RiggedSpeaker>,
    pub bumpers: Vec<BumperModel>,
    pub bumper_bars: Vec<BumperBarModel>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditExport {
    pub schema_version: u32,
    /// Horodatage fourni par l'appelant (ISO 8601). Le cœur de calcul n'a pas
    /// d'horloge — et ne doit pas en avoir, sinon deux exports du même état ne
    /// seraient plus comparables octet à octet en test.
    pub generated_at: String,
    /// Réglages sous lesquels tout ce qui suit a été calculé : coefficient de
    /// sécurité, facteur dynamique, gravité, part par flanc. Goupilles et tôles sont dans
    /// la définition de chaque enceinte.
    /// Sans eux, aucun taux de travail du document n'est reproductible.
    pub settings: Settings,
    pub definitions: Definitions,
    pub clusters: Vec<ClusterExport>,
    pub impossible: Vec<ImpossibleClusterExport>,
}

/// Construit l'export pour la sélection de grappes donnée.
///
/// Les catalogues passés sont les catalogues **complets** : c'est cette
/// fonction qui en extrait les pièces référencées, pour que l'appelant n'ait
/// pas à refaire la résolution des identifiants — et n'ait pas l'occasion de la
/// faire différemment du solveur.
pub fn build_audit_export(
    generated_at: String,
    selection: &[Cluster],
    speakers: &[RiggedSpeaker],
    bumpers: &[BumperModel],
    bumper_bars: &[BumperBarModel],
    settings: &Settings,
) -> AuditExport {
    let mut clusters = Vec::new();
    let mut impossible = Vec::new();

    for cluster in selection {
        let Some(bumper) = bumpers.iter().find(|b| b.id == cluster.bumper_model_id) else {
            impossible.push(ImpossibleClusterExport {
                id: cluster.id.clone(),
                name: cluster.name.clone(),
                reason: format!("bumper « {} » introuvable", cluster.bumper_model_id),
            });
            continue;
        };
        match compute_cluster(speakers, cluster, settings, bumper, bumper_bars) {
            Err(e) => impossible.push(ImpossibleClusterExport {
                id: cluster.id.clone(),
                name: cluster.name.clone(),
                reason: e.reason,
            }),
            Ok(result) => {
                let checks = ClusterChecks::of(&result, settings.safety_factor);
                // Même grappe, même barre, seul `k_dyn` change. Recalculée
                // plutôt que mise à l'échelle : les efforts ne sont pas tous
                // proportionnels au poids — le pull-back, lui, est résolu pour
                // tenir une assiette, donc la règle de trois serait fausse.
                let mut static_settings = settings.clone();
                static_settings.dynamic_factor = STATIC_COMPARISON_K_DYN;
                let static_worst =
                    compute_cluster(speakers, cluster, &static_settings, bumper, bumper_bars)
                        .ok()
                        .map(|r| ClusterChecks::of(&r, static_settings.safety_factor).utilization_worst)
                        .unwrap_or(checks.utilization_worst);

                let known = result.without_hardware.is_empty();
                let safety = |worst| known.then(|| safety_from(worst, settings.safety_factor));
                clusters.push(ClusterExport {
                    safety_factor: safety(checks.utilization_worst),
                    safety_factor_static: safety(static_worst),
                    definition: cluster.clone(),
                    result,
                    utilization_worst: checks.utilization_worst,
                    joint_checks: checks.joints,
                    bumper_checks: checks.bumper,
                });
            }
        }
    }

    AuditExport {
        schema_version: EXPORT_SCHEMA_VERSION,
        generated_at,
        settings: settings.clone(),
        definitions: referenced_definitions(selection, speakers, bumpers, bumper_bars),
        clusters,
        impossible,
    }
}

/// Coefficient de sécurité réel depuis un taux de travail. Le taux est rapporté
/// à `R_m / sf`, donc le facteur à la rupture est `sf / taux`.
fn safety_from(utilization: f64, safety_factor: f64) -> f64 {
    if utilization <= 0.0 {
        f64::INFINITY
    } else {
        safety_factor / utilization
    }
}

/// Pièces référencées par la sélection. Les grappes impossibles comptent aussi :
/// leurs modèles font partie de ce qu'il faut pour comprendre pourquoi elles
/// échouent.
fn referenced_definitions(
    selection: &[Cluster],
    speakers: &[RiggedSpeaker],
    bumpers: &[BumperModel],
    bumper_bars: &[BumperBarModel],
) -> Definitions {
    let used_speakers: Vec<&str> = selection
        .iter()
        .flat_map(|c| c.speaker_model_ids.iter())
        .map(String::as_str)
        .collect();
    let used_bumpers: Vec<&str> = selection
        .iter()
        .map(|c| c.bumper_model_id.as_str())
        .collect();

    let kept_bumpers: Vec<BumperModel> = bumpers
        .iter()
        .filter(|b| used_bumpers.contains(&b.id.as_str()))
        .cloned()
        .collect();

    Definitions {
        speakers: speakers
            .iter()
            .filter(|s| used_speakers.contains(&s.id.as_str()))
            .cloned()
            .collect(),
        // La barre de déport de chaque bumper : le solveur n'en regarde pas d'autre.
        bumper_bars: bumper_bars
            .iter()
            .filter(|bar| kept_bumpers.iter().any(|b| b.bar(bumper_bars).is_some_and(|own| own.id == bar.id)))
            .cloned()
            .collect(),
        bumpers: kept_bumpers,
    }
}
