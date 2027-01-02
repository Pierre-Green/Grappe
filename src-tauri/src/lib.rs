mod audio;
mod commands;
mod equipment;
mod menu;
mod persistence;
mod player;
mod seed;
mod shapes;
mod speaker_files;
mod tools;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        // Sans cette ligne, `app.dialog()` panique : le plugin est déclaré en
        // dépendance mais son état n'est enregistré qu'ici.
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            persistence::ensure_seeded(&app.handle().clone())?;
            menu::install(app.handle())?;
            // Sous Windows et Linux, le fichier double-cliqué arrive en argument.
            if let Some(path) = std::env::args().nth(1).filter(|a| {
                commands::project::is_project(a.as_ref()) || commands::parts::is_parts(a.as_ref())
            }) {
                menu::ask_file(app.handle(), path);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                tools::close(window.app_handle(), tools::LOADS);
            }
        })
        .manage(commands::project::AskedFile::default())
        .manage(speaker_files::BalloonCache::default())
        .manage(shapes::ShapeCache::default())
        .manage(commands::waves::WaveCache::default())
        .manage(speaker_files::ShownBalloons::default())
        .manage(equipment::MadeBalloons::default())
        .manage(equipment::FilePrints::default())
        .manage(commands::parts::AskedParts::default())
        .manage(commands::loudspeaker::PendingImport::default())
        .manage(commands::gll::OpenGll::default())
        .manage(commands::online::Catalogue::default())
        .manage(commands::online::Downloads::default())
        .manage(commands::examples::Examples::default())
        .manage(commands::measure::Bench::default())
        .manage(commands::listening::Listener::default())
        .manage(commands::update::PendingUpdate::default())
        .invoke_handler(tauri::generate_handler![
            menu::update_project_menu,
            tools::open_library,
            commands::update::check_update,
            commands::update::download_update,
            commands::update::install_update,
            commands::project::take_asked_file,
            commands::project::move_drafts,
            commands::project::pick_project,
            commands::project::pick_project_destination,
            commands::project::save_project_file,
            commands::project::open_project_file,
            commands::project::equip_project,
            commands::project::compare_equipment,
            commands::project::update_equipment,
            commands::project::pick_scenery,
            commands::project::read_scenery,
            commands::project::store_project_file,
            commands::project::read_project_file,
            commands::library::get_builtin_ids,
            commands::library::list_speaker_models,
            commands::library::list_bumper_models,
            commands::library::list_bumper_bar_models,
            commands::library::save_speaker_model,
            commands::library::delete_speaker_model,
            commands::library::save_bumper_model,
            commands::library::delete_bumper_model,
            commands::library::save_bumper_bar_model,
            commands::library::delete_bumper_bar_model,
            commands::library::duplicate_part,
            commands::parts::take_asked_parts,
            commands::parts::pick_parts,
            commands::parts::send_parts,
            commands::parts::preview_parts,
            commands::parts::import_parts,
            commands::parts::create_speaker,
            commands::parts::create_bumper,
            commands::parts::create_bumper_bar,
            commands::library::list_cabinets,
            commands::library::save_cabinet,
            commands::library::delete_cabinet,
            commands::library::list_targets,
            commands::library::save_target,
            commands::library::delete_target,
            commands::library::list_materials,
            commands::library::save_material,
            commands::library::delete_material,
            commands::library::material_wall,
            commands::library::list_sounds,
            commands::library::save_sound,
            commands::library::delete_sound,
            commands::sounds::import_sounds,
            commands::listening::open_player,
            commands::listening::close_player,
            commands::listening::set_player_mix,
            commands::listening::set_player_sound,
            commands::listening::seek_player,
            commands::listening::get_player_position,
            commands::listening::set_player_place,
            commands::library::list_unreadable,
            commands::library::get_settings,
            commands::library::save_settings,
            commands::rigging::compute_cluster_result,
            commands::rigging::compute_aggregate_report,
            commands::rigging::compute_wst_report,
            commands::rigging::export_clusters_for_audit,
            commands::rigging::compute_ansys_export,
            commands::rigging::export_ansys_json,
            commands::rigging::export_frame_json,
            commands::waves::compute_waves,
            commands::waves::cancel_waves,
            commands::acoustics::compute_prediction,
            commands::acoustics::compute_point_response,
            commands::acoustics::compute_autofilter,
            commands::acoustics::compute_gain_proposals,
            commands::acoustics::export_filters,
            commands::editor::open_editor,
            commands::editor::describe_speaker_sheet,
            commands::editor::refit_rear_bar,
            commands::editor::describe_bumper,
            commands::editor::check_bumpers,
            commands::editor::describe_bumper_bar,
            commands::loudspeaker::load_speaker_data,
            commands::loudspeaker::save_speaker_data,
            commands::loudspeaker::describe_speaker,
            commands::loudspeaker::import_speaker_mesh,
            commands::loudspeaker::import_speaker_balloons,
            commands::gll::pick_gll,
            commands::gll::open_gll,
            commands::gll::close_gll,
            commands::gll::find_gll_existing,
            commands::gll::import_gll_cabinets,
            commands::gll::import_gll_balloons,
            commands::examples::list_examples,
            commands::examples::download_example,
            commands::examples::save_example,
            commands::online::list_online,
            commands::online::open_online_gll,
            commands::online::open_online_grain,
            commands::loudspeaker::make_speaker_balloon,
            commands::loudspeaker::compute_speaker_radiation,
            commands::loudspeaker::list_speaker_meshes,
            commands::loudspeaker::copy_speaker_mesh,
            commands::loudspeaker::read_speaker_mesh,
            commands::loudspeaker::pick_measurements,
            commands::loudspeaker::arrange_measurements,
            commands::loudspeaker::cancel_measurements,
            commands::loudspeaker::import_measurements,
            commands::loudspeaker::compute_directivity,
            commands::loudspeaker::read_levels,
            commands::loudspeaker::read_axis,
            commands::loudspeaker::read_response,
            commands::measure::list_audio_devices,
            commands::measure::plan_capture,
            commands::measure::prepare_capture,
            commands::measure::list_captures,
            commands::measure::open_capture,
            commands::measure::delete_capture,
            commands::measure::run_capture,
            commands::measure::stop_capture,
            commands::measure::set_capture_window,
            commands::measure::compute_capture_directivity,
            commands::measure::read_capture_levels,
            commands::measure::read_capture_take,
            commands::measure::save_capture,
            commands::measure::calibrate_microphone,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = _event {
                if let Some(path) = urls.iter().find_map(|u| u.to_file_path().ok()) {
                    menu::ask_file(_app, path.to_string_lossy().into_owned());
                }
            }
        });
}
