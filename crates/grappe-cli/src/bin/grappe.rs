//! Commande `grappe` : le moteur, sans interface.

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage : grappe predict <scene.json> -o <resultat.csv>";

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ["predict", scene, "-o", out] = args[..] else { return Err(USAGE.into()) };
    let result = grappe_cli::predict(Path::new(scene))?;
    let write = |path: &Path, text: &str| fs::write(path, text).map_err(|e| format!("{} : {e}", path.display()));
    let report_path = Path::new(out).with_extension("report.json");
    write(Path::new(out), &result.csv)?;
    write(&report_path, &format!("{:#}\n", result.report))?;

    let r = &result.report;
    if r["synthetic"] == true {
        println!("DONNÉES SYNTHÉTIQUES : ne décrit aucun matériel réel.");
    }
    r["notes"].as_array().into_iter().flatten().filter_map(Value::as_str).for_each(|n| println!("- {n}"));
    println!("{} valeurs, {} inconnues, {} trop près d'une source", r["values"], r["unknown_values"], r["values_too_close"]);
    println!("{out} et {} écrits", report_path.display());
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
