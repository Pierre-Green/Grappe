//! Lecture et écriture des catalogues, des projets et des réglages.

use super::editor;
use crate::equipment;
use crate::persistence::{self, Entity, EntityKind};
use crate::speaker_files;
use grappe_acoustics::TargetGroup;
use grappe_core::scene::Scene;
use grappe_rigging::bumper::{BumperBarModel, BumperModel};
use grappe_core::cabinet::CabinetModel;
use grappe_rigging::settings::Settings;
use grappe_rigging::speaker::BelowCompatibility;
use grappe_core::sound::Sound;
use grappe_core::speaker::SpeakerModel;
use tauri::{AppHandle, Emitter};

/// Identifiants du catalogue livré avec le logiciel. L'interface s'en sert pour
/// ne pas proposer un bouton qui ne pourrait qu'échouer : la persistance refuse
/// de toucher à ces éléments.
#[tauri::command]
pub fn get_builtin_ids() -> persistence::BuiltinIds {
    persistence::builtin_ids()
}

macro_rules! list {
    ($name:ident, $model:ty) => {
        #[tauri::command]
        pub fn $name(app: AppHandle) -> Result<Vec<$model>, String> {
            persistence::list(&app)
        }
    };
}

/// Une fiche vient de changer : chaque fenêtre relit la bibliothèque.
pub fn announce(app: &AppHandle) -> Result<(), String> {
    app.emit("library-saved", ()).map_err(|e| e.to_string())
}

macro_rules! edit {
    ($save:ident, $delete:ident, $argument:ident: $model:ty) => {
        #[tauri::command]
        pub fn $save(app: AppHandle, $argument: $model) -> Result<(), String> {
            persistence::save(&app, &$argument)?;
            announce(&app)
        }

        #[tauri::command]
        pub fn $delete(app: AppHandle, id: String) -> Result<(), String> {
            // Son éditeur ouvert enregistrerait la pièce de nouveau en se fermant.
            if let Some(window) = editor::find(&app, <$model as Entity>::KIND, &id) {
                window.destroy().map_err(|e| e.to_string())?;
            }
            persistence::delete::<$model>(&app, &id)?;
            announce(&app)
        }
    };
}

// Un projet se calcule avec sa propre copie de chaque pièce : changer une fiche ici ne
// change aucune charge déjà calculée.
list!(list_speaker_models, SpeakerModel);
edit!(save_speaker_model, delete_speaker_model, speaker: SpeakerModel);
list!(list_bumper_models, BumperModel);
edit!(save_bumper_model, delete_bumper_model, bumper: BumperModel);
list!(list_bumper_bar_models, BumperBarModel);
edit!(save_bumper_bar_model, delete_bumper_bar_model, bar: BumperBarModel);
list!(list_cabinets, CabinetModel);
edit!(save_cabinet, delete_cabinet, cabinet: CabinetModel);
list!(list_targets, TargetGroup);
edit!(save_target, delete_target, target: TargetGroup);
list!(list_sounds, Sound);
edit!(save_sound, delete_sound, sound: Sound);

/// Copie une pièce sous un nouvel identifiant, choisi par l'interface. C'est le seul
/// moyen de changer une pièce livrée.
#[tauri::command(async)]
pub fn duplicate_part(app: AppHandle, kind: EntityKind, id: String, copy_id: String) -> Result<(), String> {
    let renamed = |name: &str| format!("{name} (copie)");
    match kind {
        EntityKind::Speakers => {
            let mut copy: SpeakerModel = persistence::load(&app, &id)?;
            // La copie se monte sous elle-même là où l'original le faisait.
            let own = copy.rigging().below(&id).cloned();
            copy.compatible_below.extend(own.map(|c| BelowCompatibility { speaker_model_id: copy_id.clone(), ..c }));
            (copy.name, copy.id) = (renamed(&copy.name), copy_id.clone());
            // Ses mesures d'abord : sans elles, pas de copie.
            speaker_files::copy_folder(&app, &id, &copy_id)?;
            persistence::save(&app, &copy)?;
        }
        EntityKind::Cabinets => {
            let mut copy: CabinetModel = persistence::load(&app, &id)?;
            (copy.name, copy.id) = (renamed(&copy.name), copy_id.clone());
            // Ses mesures d'abord : sans elles, pas de copie.
            speaker_files::copy_folder(&app, &id, &copy_id)?;
            persistence::save(&app, &copy)?;
        }
        EntityKind::Bumpers => {
            let mut copy: BumperModel = persistence::load(&app, &id)?;
            // La barre livrée nomme le bumper livré : la copie doit nommer sa barre.
            copy.bumper_bar_id = copy.bar(&persistence::list(&app)?).map(|b| b.id.clone());
            (copy.name, copy.id) = (renamed(&copy.name), copy_id);
            persistence::save(&app, &copy)?;
        }
        EntityKind::BumperBars => {
            let mut copy: BumperBarModel = persistence::load(&app, &id)?;
            // Un bumper garde sa barre tant qu'on ne lui en donne pas une autre.
            copy.compatible_bumpers.clear();
            (copy.name, copy.id) = (renamed(&copy.name), copy_id);
            persistence::save(&app, &copy)?;
        }
        _ => return Err("cette pièce ne se copie pas ici".into()),
    }
    announce(&app)
}

/// Les fichiers du dossier de données que le logiciel ne sait pas lire.
#[tauri::command(async)]
pub fn list_unreadable(app: AppHandle) -> Result<Vec<persistence::Unreadable>, String> {
    persistence::unreadable(&app)
}

list!(list_scenes, Scene);

/// Un brouillon s'enregistre avec son matériel, comme un fichier projet.
#[tauri::command(async)]
pub fn save_scene(app: AppHandle, scene: Scene) -> Result<(), String> {
    persistence::save(&app, &equipment::packed(&app, scene)?)
}

#[tauri::command]
pub fn delete_scene(app: AppHandle, id: String) -> Result<(), String> {
    persistence::delete::<Scene>(&app, &id)
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> Result<Settings, String> {
    persistence::load_settings(&app)
}

#[tauri::command]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<(), String> {
    persistence::save_settings(&app, &settings)
}
