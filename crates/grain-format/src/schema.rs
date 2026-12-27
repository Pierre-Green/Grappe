//! Les schémas JSON du format, embarqués.

use jsonschema::Validator;
use serde_json::Value;
use std::sync::OnceLock;

macro_rules! schemas {
    ($($name:literal),*) => {
        [$(($name, include_str!(concat!("../../../docs/grain/schemas/", $name, ".schema.json")))),*]
    };
}
const SCHEMAS: [(&str, &str); 7] =
    schemas!("manifest", "element", "interface-type", "filter", "correction", "limits", "session");

/// Le schéma d'un fichier JSON, d'après son chemin.
fn name_of(path: &str) -> Option<&'static str> {
    Some(match path.split('/').next()? {
        "manifest.json" => "manifest",
        "element.json" => "element",
        "interfaces" => "interface-type",
        "filters" => "filter",
        "corrections" => "correction",
        "limits" => "limits",
        "sessions" => "session",
        _ => return None,
    })
}

/// Écarts entre un fichier JSON et son schéma : où, et quoi.
pub fn errors(path: &str, value: &Value) -> Vec<(String, String)> {
    static VALIDATORS: OnceLock<Vec<(&str, Validator)>> = OnceLock::new();
    let validators = VALIDATORS.get_or_init(|| {
        let compile = |raw| jsonschema::validator_for(&serde_json::from_str(raw).expect("schéma embarqué illisible"));
        SCHEMAS.iter().map(|(name, raw)| (*name, compile(raw).expect("schéma embarqué invalide"))).collect()
    });
    let Some(name) = name_of(path) else { return vec![(String::new(), "aucun schéma pour ce fichier".into())] };
    let (_, validator) = validators.iter().find(|(n, _)| *n == name).expect("tous les schémas sont embarqués");
    validator.iter_errors(value).map(|e| (e.instance_path().to_string(), e.to_string())).collect()
}
