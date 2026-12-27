//! Commande `grain` : vérifier, décrire et fabriquer des fichiers `.grain`.

use grain_format::{check, pack, Finding, Grain, Severity};
use serde_json::Value;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage :
  grain validate <fichier.grain>
  grain inspect <fichier.grain>
  grain pack <dossier> [-o <fichier.grain>]";

fn open(path: &str) -> Result<Grain<BufReader<File>>, String> {
    Grain::open(BufReader::new(File::open(path).map_err(|e| format!("{path} : {e}"))?))
}

fn items(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// Une valeur à lire, `inconnu` si elle manque.
fn show(v: &Value, unit: &str) -> String {
    match v {
        Value::Null => "inconnu".into(),
        Value::String(s) => s.clone(),
        Value::Array(a) => format!("[{}]{unit}", a.iter().map(|v| show(v, "")).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => o.iter().map(|(k, v)| format!("{k} {}", show(v, unit))).collect::<Vec<_>>().join(", "),
        v => format!("{v}{unit}"),
    }
}

fn validate(path: &str) -> Result<bool, String> {
    let grain = open(path)?;
    let findings = check(&grain);
    let (errors, unknown): (Vec<&Finding>, Vec<&Finding>) = findings.iter().partition(|f| f.severity == Severity::Error);
    errors.iter().for_each(|f| println!("erreur   {f}"));
    unknown.iter().for_each(|f| println!("inconnu  {f}"));
    if grain.manifest()["synthetic"] == true {
        println!("Données synthétiques : ne décrit aucun matériel réel.");
    }
    if errors.is_empty() {
        println!("Format valide, {} donnée(s) inconnue(s). Ne dit rien de la résistance du matériel.", unknown.len());
    } else {
        println!("Format non valide : {} erreur(s).", errors.len());
    }
    Ok(errors.is_empty())
}

fn inspect(path: &str) -> Result<bool, String> {
    let grain = open(path)?;
    let (manifest, element) = (grain.manifest(), grain.element());
    println!("{} — {} {}", show(&manifest["name"], ""), show(&manifest["id"], ""), show(&manifest["version"], ""));
    if manifest["synthetic"] == true {
        println!("DONNÉES SYNTHÉTIQUES");
    }
    println!("Type                {}", show(&element["kind"], ""));
    println!("Licence des données {}", show(&manifest["data_license"], ""));
    println!("Empreinte           {}", grain.fingerprint());
    println!("Masse               {}", show(&element["mechanical"]["mass_kg"], " kg"));
    println!("Centre de gravité   {}", show(&element["mechanical"]["cog_m"], " m"));
    for source in items(&element["acoustic"]["sources"]) {
        println!("Source {} : entrée {}, position {}", show(&source["id"], ""), show(&source["input"], ""), show(&source["position_m"], " m"));
        for balloon in items(&source["balloons"]) {
            let file = show(&balloon["file"], "");
            let shape = grain.array(&file).map(|a| format!("{:?}", a.shape)).unwrap_or_default();
            println!("  {file} {shape} directions × fréquences, {}, {}", show(&balloon["origin"], ""), show(&balloon["calibration"], ""));
        }
    }
    for variant in items(&element["variants"]) {
        let removed = items(&variant["remove_sources"]);
        let without = if removed.is_empty() { String::new() } else { format!(", sans {}", show(&variant["remove_sources"], "")) };
        println!("Variante {}{without}", show(&variant["id"], ""));
    }
    for i in items(&element["interfaces"]) {
        println!(
            "Interface {} : {} v{}, côté {}, angles {}, charge admissible {}",
            show(&i["id"], ""), show(&i["type"], ""), i["type_version"], show(&i["side"], ""),
            show(&i["allowed_splay_deg"], "°"), show(&i["working_load_n"], " N"),
        );
    }
    let total: u64 = grain.files().map(|(_, size)| size).sum();
    println!("{} fichiers, {total} octets", grain.files().count());
    Ok(true)
}

fn run() -> Result<bool, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["validate", path] => validate(path),
        ["inspect", path] => inspect(path),
        ["pack", dir] => {
            let name = Path::new(dir).canonicalize().map_err(|e| format!("{dir} : {e}"))?;
            packed(dir, name.with_extension("grain").file_name().map(PathBuf::from).ok_or(USAGE)?)
        }
        ["pack", dir, "-o", out] => packed(dir, out.into()),
        _ => Err(USAGE.into()),
    }
}

fn packed(dir: &str, out: PathBuf) -> Result<bool, String> {
    let grain = pack(Path::new(dir), &out)?;
    println!("{} écrit, empreinte {}", out.display(), grain.fingerprint());
    Ok(true)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
