//! Export en lot des efforts sur le cadre de chaque boîte, en JSON Lines.
//!
//! ```text
//! cargo run --release -p grappe-core --bin grappe-frame-batch -- \
//!     --assets src-tauri/assets --out frames.jsonl \
//!     --speaker <identifiant> --bumper <identifiant> \
//!     [--settings <settings.json>] [--project <projet.grappe>]... \
//!     [--max-flown 16] [--max-stack 5]
//! ```
//!
//! `--project` ajoute les grappes d'un projet telles quelles. Les configurations que le
//! solveur refuse sont listées, avec leur raison, dans `<out>.summary.json`.

use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use grappe_core::project::read_scene;
use grappe_rigging::bumper::{BumperBarModel, BumperModel};
use grappe_rigging::frame::{write_frame_batch_jsonl, FrameBatchSpec};
use grappe_rigging::settings::Settings;
use grappe_rigging::speaker::RiggedSpeaker;
use serde::de::DeserializeOwned;

fn read_dir<T: DeserializeOwned>(dir: &Path) -> Result<Vec<T>, String> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{} : {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|p| {
            let raw = fs::read_to_string(p).map_err(|e| format!("{} : {e}", p.display()))?;
            serde_json::from_str(&raw).map_err(|e| format!("{} illisible : {e}", p.display()))
        })
        .collect()
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut assets: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut settings_path: Option<PathBuf> = None;
    let mut projects = Vec::new();
    let (mut speaker, mut bumper_id) = (None, None);
    let mut spec = FrameBatchSpec::new("", "");
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} attend une valeur"));
        match arg.as_str() {
            "--assets" => assets = Some(value()?.into()),
            "--out" => out = Some(value()?.into()),
            "--settings" => settings_path = Some(value()?.into()),
            "--project" => projects.push(PathBuf::from(value()?)),
            "--speaker" => speaker = Some(value()?),
            "--bumper" => bumper_id = Some(value()?),
            "--max-flown" => {
                spec.flown_sizes = (1..=value()?.parse().map_err(|e| format!("--max-flown : {e}"))?).collect()
            }
            "--max-stack" => {
                spec.stack_sizes = (1..=value()?.parse().map_err(|e| format!("--max-stack : {e}"))?).collect()
            }
            other => return Err(format!("argument inconnu : {other}")),
        }
    }
    let assets = assets.ok_or("--assets manquant")?;
    let out = out.ok_or("--out manquant")?;
    spec.speaker_model_id = speaker.ok_or("--speaker manquant")?;
    spec.bumper_model_id = bumper_id.ok_or("--bumper manquant")?;

    let speakers: Vec<RiggedSpeaker> = read_dir(&assets.join("speakers"))?;
    let bumpers: Vec<BumperModel> = read_dir(&assets.join("bumpers"))?;
    let bars: Vec<BumperBarModel> = read_dir(&assets.join("bumper-bars"))?;
    let bumper = bumpers
        .into_iter()
        .find(|b| b.id == spec.bumper_model_id)
        .ok_or_else(|| format!("bumper « {} » introuvable", spec.bumper_model_id))?;
    let settings = match settings_path {
        Some(p) => serde_json::from_str(&fs::read_to_string(&p).map_err(|e| e.to_string())?)
            .map_err(|e| format!("{} illisible : {e}", p.display()))?,
        None => Settings::default(),
    };
    for path in &projects {
        let failed = |e: String| format!("{} : {e}", path.display());
        let raw = fs::read(path).map_err(|e| failed(e.to_string()))?;
        let project = read_scene(&raw, "").map_err(failed)?;
        // Une copie de projet a les mêmes grappes : une seule fois chacune.
        for c in project.clusters {
            if !spec.extra_clusters.iter().any(|e| e.id == c.id) {
                spec.extra_clusters.push(c);
            }
        }
    }

    let file = fs::File::create(&out).map_err(|e| format!("{} : {e}", out.display()))?;
    let mut writer = BufWriter::new(file);
    let summary = write_frame_batch_jsonl(&spec, &speakers, &settings, &bumper, &bars, &mut writer)
        .map_err(|e| e.to_string())?;
    let summary_path = out.with_extension("summary.json");
    fs::write(&summary_path, serde_json::to_string_pretty(&summary).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    eprintln!(
        "{} configurations, {} boîtes → {} ; {} refusées (voir {})",
        summary.configs,
        summary.boxes,
        out.display(),
        summary.skipped.len(),
        summary_path.display()
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erreur : {e}");
            ExitCode::FAILURE
        }
    }
}
