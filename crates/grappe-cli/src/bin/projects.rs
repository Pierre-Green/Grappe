//! Commande `projects` : ce que contient chaque projet `.grappe`, une ligne de JSON par fichier.
//! Lancée par `scripts/online.mjs`, qui l'écrit dans `projects/manifest.json`.

use grappe_core::project;
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::BufReader;
use std::process::ExitCode;

/// Les noms des enceintes que le projet utilise.
#[derive(Serialize)]
struct Content {
    speakers: BTreeSet<String>,
}

fn describe(path: &str) -> Result<(), String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let scene = project::read(BufReader::new(file), "", |_, _| Ok(()))?;
    let used: BTreeSet<&String> = scene.clusters.iter().flat_map(|c| &c.speaker_model_ids).chain(scene.cabinets.iter().map(|c| &c.model_id)).collect();
    let all = &scene.equipment;
    let sheets = all.speakers.iter().map(|s| (&s.id, &s.name)).chain(all.cabinets.iter().map(|c| (&c.id, &c.name)));
    let speakers = sheets.filter(|(id, _)| used.contains(id)).map(|(_, name)| name.clone()).collect();
    println!("{}", serde_json::to_string(&Content { speakers }).map_err(|e| e.to_string())?);
    Ok(())
}

fn main() -> ExitCode {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() {
        eprintln!("usage : projects <fichier.grappe>…");
        return ExitCode::from(2);
    }
    match files.iter().try_for_each(|f| describe(f).map_err(|e| format!("{f} : {e}"))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
