//! Lecture d'une archive `.grain`. Rien n'est écrit sur le disque.

use crate::{hex, json, npy, path, GRAIN_VERSION};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};
use zip::{CompressionMethod, ZipArchive};

const MANIFEST: &str = "manifest.json";
const ELEMENT: &str = "element.json";

/// Au-delà, le fichier est refusé.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub files: usize,
    pub json_bytes: u64,
    pub file_bytes: u64,
    pub total_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self { files: 4096, json_bytes: 16 << 20, file_bytes: 2 << 30, total_bytes: 8 << 30 }
    }
}

/// Un `.grain` dont chaque octet a été vérifié. Les tableaux restent dans l'archive :
/// ils se lisent à la demande.
pub struct Grain<R> {
    zip: ZipArchive<R>,
    /// Chemin → taille et empreinte, manifeste compris.
    files: BTreeMap<String, (u64, String)>,
    json: BTreeMap<String, Value>,
    arrays: BTreeMap<String, npy::Header>,
}

/// Recopie la sortie en la comptant et en calculant son empreinte. S'arrête à `limit` :
/// la taille annoncée par l'archive peut mentir.
fn drain(mut from: impl Read, limit: u64, keep: usize) -> Result<(Vec<u8>, u64, String), String> {
    let (mut head, mut total, mut hash) = (Vec::new(), 0u64, Sha256::new());
    let mut buffer = vec![0; 64 << 10];
    loop {
        let n = from.read(&mut buffer).map_err(|e| format!("fichier abîmé : {e}"))?;
        if n == 0 {
            return Ok((head, total, hex(hash.finalize())));
        }
        total += n as u64;
        if total > limit {
            return Err(format!("plus de {limit} octets, taille admise ou annoncée"));
        }
        hash.update(&buffer[..n]);
        let room = keep.saturating_sub(head.len()).min(n);
        head.extend(&buffer[..room]);
    }
}

fn is_json(path: &str) -> bool {
    path.ends_with(".json")
}

/// Un modèle 3D ne doit pas aller chercher un autre fichier ni une adresse.
fn check_glb(bytes: &[u8]) -> Result<(), String> {
    let word = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().expect("4 octets")) as usize);
    if bytes.get(..4) != Some(b"glTF") || word(4) != Some(2) || word(8) != Some(bytes.len()) || word(16) != Some(0x4E4F_534A) {
        return Err("ce n'est pas un glTF binaire version 2".into());
    }
    let end = word(12).and_then(|n| n.checked_add(20)).ok_or("glTF coupé")?;
    let scene = json::parse(bytes.get(20..end).ok_or("glTF coupé")?)?;
    for list in ["buffers", "images"] {
        for item in scene[list].as_array().into_iter().flatten() {
            if item["uri"].as_str().is_some_and(|uri| !uri.starts_with("data:")) {
                return Err("le modèle 3D désigne un fichier extérieur".into());
            }
        }
    }
    Ok(())
}

impl<R: Read + Seek> Grain<R> {
    pub fn open(source: R) -> Result<Self, String> {
        Self::open_with(source, Limits::default())
    }

    pub fn open_with(source: R, limits: Limits) -> Result<Self, String> {
        let mut zip = ZipArchive::new(source).map_err(|e| format!("ce n'est pas une archive lisible : {e}"))?;
        if zip.has_duplicate_names() {
            return Err("archive refusée : deux fichiers ont le même nom".into());
        }
        if zip.len() > limits.files {
            return Err(format!("archive refusée : plus de {} fichiers", limits.files));
        }
        let (mut names, mut folded) = (BTreeSet::new(), BTreeSet::new());
        for i in 0..zip.len() {
            let entry = zip.by_index_raw(i).map_err(|e| format!("archive abîmée : {e}"))?;
            let name = std::str::from_utf8(entry.name_raw()).map_err(|_| "archive refusée : nom de fichier illisible")?;
            // Certains outils écrivent aussi les dossiers.
            if entry.size() == 0 && name.strip_suffix('/').is_some_and(path::is_folder) {
                continue;
            }
            path::check(name)?;
            if entry.encrypted() {
                return Err(format!("{name} est chiffré"));
            }
            if !matches!(entry.compression(), CompressionMethod::Stored | CompressionMethod::Deflated) {
                return Err(format!("{name} : compression non admise"));
            }
            if entry.unix_mode().is_some_and(|m| !matches!(m & 0o170000, 0 | 0o100000)) {
                return Err(format!("{name} n'est pas un fichier ordinaire"));
            }
            if !folded.insert(name.to_ascii_lowercase()) {
                return Err(format!("{name} : deux noms ne diffèrent que par la casse"));
            }
            names.insert(name.to_string());
        }

        let mut grain = Self { zip, files: BTreeMap::new(), json: BTreeMap::new(), arrays: BTreeMap::new() };
        if !names.contains(MANIFEST) {
            return Err("il manque manifest.json".into());
        }
        grain.take(MANIFEST, limits.json_bytes, None)?;
        let manifest = grain.manifest();
        if manifest["format"] != "grain" {
            return Err("ce n'est pas un fichier .grain".into());
        }
        // Avant le schéma : un format plus récent mérite un message clair.
        if manifest["grain_version"] != GRAIN_VERSION {
            return Err(format!("version {} du format, ce logiciel lit la {GRAIN_VERSION}", manifest["grain_version"]));
        }
        grain.check_schema(MANIFEST)?;

        let mut listed = BTreeMap::new();
        let mut total = grain.files[MANIFEST].0;
        for file in grain.manifest()["files"].as_array().into_iter().flatten() {
            let (Some(name), Some(size), Some(hash)) = (file["path"].as_str(), file["size_bytes"].as_u64(), file["sha256"].as_str()) else {
                return Err("manifest.json : liste de fichiers illisible".into());
            };
            total = total.saturating_add(size);
            if size > limits.file_bytes || total > limits.total_bytes || (is_json(name) && size > limits.json_bytes) {
                return Err(format!("{name} : taille démesurée"));
            }
            if !names.contains(name) {
                return Err(format!("{name} est au manifeste mais pas dans l'archive"));
            }
            if listed.insert(name.to_string(), (size, hash.to_string())).is_some() {
                return Err(format!("{name} est deux fois au manifeste"));
            }
        }
        if let Some(extra) = names.iter().find(|n| *n != MANIFEST && !listed.contains_key(*n)) {
            return Err(format!("{extra} n'est pas au manifeste"));
        }
        if !listed.contains_key(ELEMENT) {
            return Err("il manque element.json".into());
        }
        for (name, expected) in listed {
            grain.take(&name, expected.0, Some(&expected.1))?;
        }
        let files: Vec<String> = grain.json.keys().cloned().collect();
        files.iter().try_for_each(|f| grain.check_schema(f))?;
        Ok(grain)
    }

    /// Lit un fichier, le vérifie et retient ce qui sert : le JSON entier, l'en-tête d'un tableau.
    fn take(&mut self, name: &str, limit: u64, hash: Option<&str>) -> Result<(), String> {
        let whole = is_json(name) || name.ends_with(".glb");
        let entry = self.zip.by_name(name).map_err(|e| format!("{name} : {e}"))?;
        let keep = if whole { usize::MAX } else { npy::HEAD_BYTES };
        let (head, size, actual) = drain(entry, limit, keep).map_err(|e| format!("{name} : {e}"))?;
        if hash.is_some_and(|h| h != actual || size != limit) {
            return Err(format!("{name} ne correspond pas à son empreinte : fichier abîmé ou modifié"));
        }
        let failed = |e: String| format!("{name} : {e}");
        if is_json(name) {
            self.json.insert(name.into(), json::parse(&head).map_err(failed)?);
        } else if name.ends_with(".npy") {
            self.arrays.insert(name.into(), npy::header(&head, size).map_err(failed)?);
        } else if name.ends_with(".glb") {
            check_glb(&head).map_err(failed)?;
        }
        self.files.insert(name.into(), (size, actual));
        Ok(())
    }

    fn check_schema(&self, name: &str) -> Result<(), String> {
        let errors = crate::schema::errors(name, &self.json[name]);
        if errors.is_empty() {
            return Ok(());
        }
        let lines: Vec<String> = errors.iter().map(|(at, what)| format!("  {name}{at} : {what}")).collect();
        Err(format!("structure non conforme au format :\n{}", lines.join("\n")))
    }

    /// Relit un fichier et revérifie son empreinte : le disque a pu changer depuis.
    pub fn read(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let (size, hash) = self.files.get(name).cloned().ok_or_else(|| format!("{name} n'existe pas"))?;
        let entry = self.zip.by_name(name).map_err(|e| format!("{name} : {e}"))?;
        let (bytes, _, actual) = drain(entry, size, usize::MAX).map_err(|e| format!("{name} : {e}"))?;
        if actual != hash {
            return Err(format!("{name} a changé pendant la lecture"));
        }
        Ok(bytes)
    }
}

impl<R> Grain<R> {
    pub fn manifest(&self) -> &Value {
        &self.json[MANIFEST]
    }
    pub fn element(&self) -> &Value {
        &self.json[ELEMENT]
    }
    /// Un fichier JSON de l'archive.
    pub fn json(&self, name: &str) -> Option<&Value> {
        self.json.get(name)
    }
    /// L'en-tête d'un tableau de l'archive.
    pub fn array(&self, name: &str) -> Option<&npy::Header> {
        self.arrays.get(name)
    }
    /// Chemins et tailles, manifeste compris.
    pub fn files(&self) -> impl Iterator<Item = (&str, u64)> {
        self.files.iter().map(|(name, (size, _))| (name.as_str(), *size))
    }
    /// L'empreinte du contenu, la même quand l'archive est refaite à l'identique.
    pub fn fingerprint(&self) -> String {
        let lines: String = self.files.iter().map(|(name, (_, hash))| format!("{hash}  {name}\n")).collect();
        hex(Sha256::digest(lines))
    }
}
