//! Modèle persisté d'une scène (un « projet » à l'écran) : grappes et enceintes
//! posées, surfaces, et conditions atmosphériques. Mètres et degrés, repère de
//! `grappe_acoustics`.

use crate::equipment::{is_fingerprint, Equipment};
use crate::layers::Layer;
use grappe_acoustics::air::Atmosphere;
use grappe_acoustics::material::THICKNESS_MM;
use grappe_acoustics::matrix::Matrix;
use grappe_acoustics::scene::{AutofilterSettings, Phase, SceneTarget, Surface};
use grappe_acoustics::subs::SubSetup;
use grappe_rigging::cluster::Cluster;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Une grappe enregistrée, posée dans la scène. Elle référence la grappe par id :
/// modifier ses splays dans l'éditeur se répercute ici.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacedArray {
    pub id: String,
    pub name: String,
    pub cluster_id: String,
    /// Position au sol du centre de l'enceinte du haut, m.
    pub x: f64,
    pub y: f64,
    /// Altitude du dessous du bumper, m. `None` : celle de la grappe.
    pub bumper_height: Option<f64>,
    /// Orientation autour de la verticale, degrés, positive vers la gauche (+y).
    pub azimuth_deg: f64,
    /// Gain général, dB.
    pub gain_db: f64,
    /// Canaux du programme reçus. Absent d'un projet d'avant : mono.
    #[serde(default)]
    pub matrix: Matrix,
    /// Retard et polarité de toute la grappe. Absents d'un projet d'avant : aucun.
    #[serde(default)]
    pub delay_ms: f64,
    #[serde(default)]
    pub inverted: bool,
    pub enabled: bool,
}

/// Une enceinte posée seule : sub ou point source (`crate::cabinet`), ou une
/// enceinte de grappe (`crate::speaker`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacedCabinet {
    pub id: String,
    pub name: String,
    pub model_id: String,
    /// Centre de la caisse au sol, m, et altitude de son dessous.
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Orientation autour de la verticale, degrés, positive vers la gauche (+y).
    pub azimuth_deg: f64,
    /// Inclinaison, degrés, positive nez vers le bas.
    pub tilt_deg: f64,
    pub gain_db: f64,
    /// Voir `PlacedArray::matrix`.
    #[serde(default)]
    pub matrix: Matrix,
    pub delay_ms: f64,
    pub inverted: bool,
    pub enabled: bool,
    /// Subs seulement : plusieurs caisses de ce modèle, réglées ensemble. `x` et `y` sont
    /// alors la caisse avant du milieu, et l'inclinaison ne compte pas. `None` : une seule.
    #[serde(default)]
    pub setup: Option<SubSetup>,
}

/// Une place d'écoute fixe : on y lit la réponse et on y écoute la salle. Aucun calcul de
/// carte ne la lit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mic {
    pub id: String,
    pub name: String,
    /// Position de la capsule, m.
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// Un modèle 3D posé dans la salle : scène, pont, mur, bâtiment. Avec un matériau, ses grandes
/// faces renvoient le son.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scenery {
    pub id: String,
    pub name: String,
    /// Empreinte du GLB allégé, dans l'unité et les axes du fichier d'origine.
    pub file: String,
    /// Une unité du fichier, en millimètres.
    pub unit_mm: f64,
    /// Bascule autour de x puis de y, degrés : redresse un fichier dont le haut n'est pas z.
    pub tilt_deg: [f64; 2],
    /// Milieu de l'emprise au sol et altitude du dessous, une fois redressé, m.
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub azimuth_deg: f64,
    /// De 0 à 1.
    pub opacity: f64,
    /// Ce dont il est fait. `None`, comme dans un projet d'avant : un simple décor.
    #[serde(default)]
    pub material_id: Option<String>,
    /// Épaisseur de ses parois s'il est creux, mm. `None` : plein, son volume dit l'épaisseur.
    #[serde(default)]
    pub wall_mm: Option<f64>,
    /// `false` : hors du calcul. Absent d'un projet d'avant : compté.
    #[serde(default = "counted")]
    pub enabled: bool,
}

fn counted() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    pub id: String,
    pub name: String,
    pub atmosphere: Atmosphere,
    /// Le matériau du sol, plat à `z = 0`. `None`, comme dans un projet d'avant : il ne renvoie
    /// rien.
    #[serde(default)]
    pub ground_material_id: Option<String>,
    /// Le grave se calcule comme une onde. Absent d'un projet d'avant : non.
    #[serde(default)]
    pub waves: bool,
    /// Absente des projets d'avant : la vraie. Un temps, un simple oui ou non, `aligned`.
    #[serde(default, alias = "aligned")]
    pub phase: Phase,
    /// Les montages du projet, posés dans la salle ou non : il les possède.
    #[serde(default)]
    pub clusters: Vec<Cluster>,
    pub arrays: Vec<PlacedArray>,
    /// Absent des scènes enregistrées avant les enceintes posées.
    #[serde(default)]
    pub cabinets: Vec<PlacedCabinet>,
    pub surfaces: Vec<Surface>,
    /// Places d'écoute fixes. Absent des projets d'avant.
    #[serde(default)]
    pub mics: Vec<Mic>,
    /// Modèles 3D du décor. Absent des projets d'avant.
    #[serde(default)]
    pub scenery: Vec<Scenery>,
    /// Absent des scènes enregistrées avant l'autofilter : coupé par défaut.
    #[serde(default)]
    pub autofilter: AutofilterSettings,
    /// Équilibre tonal visé. `None` : chaque bande est seulement égalisée.
    #[serde(default)]
    pub target: Option<SceneTarget>,
    /// Les pièces du projet. Vide dans un projet d'avant : elles viennent alors de
    /// la bibliothèque.
    #[serde(default)]
    pub equipment: Equipment,
    /// Ordre, groupes, masqués et verrouillés. Vide dans un projet d'avant.
    #[serde(default)]
    pub layers: Vec<Layer>,
}

impl Scenery {
    /// Le calcul le lit : il a un matériau, et rien ne le coupe lui-même.
    pub fn counts(&self) -> bool {
        self.enabled && self.material_id.is_some()
    }
}

impl Scene {
    /// Empreintes de tous les fichiers que le projet emporte.
    pub fn files(&self) -> BTreeSet<&str> {
        let mut files = self.equipment.files();
        files.extend(self.scenery.iter().map(|m| m.file.as_str()));
        files
    }

    /// Cette scène peut venir d'un fichier reçu.
    pub fn check(&self) -> Result<(), String> {
        self.equipment.check()?;
        if let Some(wrong) = self.scenery.iter().find(|m| m.wall_mm.is_some_and(|t| !THICKNESS_MM.contains(&t))) {
            return Err(format!("« {} » : épaisseur de paroi hors domaine", wrong.name));
        }
        match self.scenery.iter().find(|m| !is_fingerprint(&m.file)) {
            Some(wrong) => Err(format!("empreinte invalide : « {} »", wrong.file)),
            None => Ok(()),
        }
    }
}
