//! Statique des grappes, critères WST et exports pour la mécanique.

use super::save_json;
use crate::equipment;
use crate::persistence;
use grappe_rigging::ansys::{ansys_export, AnsysLoadCase};
use grappe_rigging::bumper::BumperModel;
use grappe_rigging::cluster::Cluster;
use grappe_core::equipment::{Equipment, Needs};
use grappe_rigging::export::build_audit_export;
use grappe_rigging::frame::frame_export;
use grappe_rigging::settings::Settings;
use grappe_acoustics::wst::{WstInputs, WstReport};
use grappe_core::speaker::{rigging, wst_report, SpeakerModel};
use grappe_rigging::speaker::RiggedSpeaker;
use grappe_rigging::{compute_aggregate, compute_cluster, AggregateReport, ClusterResult};
use tauri::AppHandle;

/// Les pièces et réglages dont dépend toute la statique.
struct Catalog {
    speakers: Vec<RiggedSpeaker>,
    parts: Equipment,
    settings: Settings,
}

impl Catalog {
    /// Le matériel du projet, complété par la bibliothèque s'il y manque une pièce :
    /// celle d'une grappe en cours de montage, ou d'un aperçu hors projet.
    fn load(app: &AppHandle, clusters: &[Cluster], equipment: Option<Equipment>) -> Result<Self, String> {
        let mut parts = equipment.unwrap_or_default();
        equipment::complete_sheets(app, &mut parts, &Needs::of_clusters(clusters))?;
        Ok(Self { speakers: rigging(&parts.speakers), parts, settings: persistence::load_settings(app)? })
    }

    fn bumper_of(&self, cluster: &Cluster) -> Result<&BumperModel, String> {
        self.parts
            .bumpers
            .iter()
            .find(|b| b.id == cluster.bumper_model_id)
            .ok_or_else(|| format!("bumper « {} » introuvable", cluster.bumper_model_id))
    }
}

/// Prend la grappe en paramètre plutôt que son id : sert aussi bien à
/// prévisualiser une grappe en cours d'édition qu'à recalculer une grappe
/// enregistrée.
#[tauri::command(async)]
pub fn compute_cluster_result(
    app: AppHandle,
    cluster: Cluster,
    equipment: Option<Equipment>,
) -> Result<ClusterResult, String> {
    let c = Catalog::load(&app, std::slice::from_ref(&cluster), equipment)?;
    compute_cluster(&c.speakers, &cluster, &c.settings, c.bumper_of(&cluster)?, &c.parts.bumper_bars)
        .map_err(|e| e.reason)
}

/// Critères WST (brief : boîte à outils). `speaker_model_id` renseigné : le pas
/// entre centres acoustiques est dérivé de la géométrie réelle de l'enceinte,
/// angle par angle — le jour en façade s'ouvre avec l'inclinaison. Sinon, tout
/// vient des champs saisis.
#[tauri::command(async)]
pub fn compute_wst_report(
    app: AppHandle,
    inputs: WstInputs,
    speaker_model_id: Option<String>,
) -> Result<WstReport, String> {
    let speaker_model = match &speaker_model_id {
        Some(id) => Some(persistence::load::<SpeakerModel>(&app, id)?),
        None => None,
    };
    Ok(wst_report(&inputs, speaker_model.as_ref()))
}

/// Les cas les plus défavorables sur les grappes d'un projet.
#[tauri::command(async)]
pub fn compute_aggregate_report(
    app: AppHandle,
    clusters: Vec<Cluster>,
    equipment: Option<Equipment>,
) -> Result<AggregateReport, String> {
    let c = Catalog::load(&app, &clusters, equipment)?;
    Ok(compute_aggregate(&c.speakers, &clusters, &c.settings, &c.parts.bumpers, &c.parts.bumper_bars))
}

/// Export d'audit : un JSON autoportant décrivant une sélection de grappes,
/// écrit via la boîte de dialogue système.
///
/// Les grappes arrivent dans l'ordre de l'écran, celui que le relecteur retrouvera.
///
/// `generated_at` vient de l'interface : le cœur de calcul n'a pas d'horloge.
#[tauri::command]
pub async fn export_clusters_for_audit(
    app: AppHandle,
    clusters: Vec<Cluster>,
    equipment: Option<Equipment>,
    generated_at: String,
    suggested_file_name: String,
) -> Result<Option<String>, String> {
    let c = Catalog::load(&app, &clusters, equipment)?;
    if clusters.is_empty() {
        return Err("aucune grappe à exporter".into());
    }

    let export = build_audit_export(
        generated_at,
        &clusters,
        &c.speakers,
        &c.parts.bumpers,
        &c.parts.bumper_bars,
        &c.settings,
    );
    save_json(&app, "Exporter les grappes pour audit", &suggested_file_name, &export)
}

/// Données Ansys de la popup Bumper, pour la grappe telle qu'éditée.
#[tauri::command(async)]
pub fn compute_ansys_export(
    app: AppHandle,
    cluster: Cluster,
    equipment: Option<Equipment>,
) -> Result<AnsysLoadCase, String> {
    let c = Catalog::load(&app, std::slice::from_ref(&cluster), equipment)?;
    ansys_export(&c.speakers, &cluster, &c.settings, c.bumper_of(&cluster)?, &c.parts.bumper_bars)
        .map_err(|e| e.reason)
}

/// Même cas de charge, écrit en JSON — pour un futur script Mechanical.
#[tauri::command]
pub async fn export_ansys_json(
    app: AppHandle,
    cluster: Cluster,
    equipment: Option<Equipment>,
    suggested_file_name: String,
) -> Result<Option<String>, String> {
    let case = compute_ansys_export(app.clone(), cluster, equipment)?;
    save_json(&app, "Exporter les données Ansys", &suggested_file_name, &case)
}

/// Export « cadre » : les efforts sur les goupilles du cadre de chaque boîte.
#[tauri::command]
pub async fn export_frame_json(
    app: AppHandle,
    cluster: Cluster,
    equipment: Option<Equipment>,
    suggested_file_name: String,
) -> Result<Option<String>, String> {
    let c = Catalog::load(&app, std::slice::from_ref(&cluster), equipment)?;
    let boxes = frame_export(&c.speakers, &cluster, &c.settings, c.bumper_of(&cluster)?, &c.parts.bumper_bars)
        .map_err(|e| e.reason)?;
    save_json(&app, "Exporter les efforts sur le cadre", &suggested_file_name, &boxes)
}
