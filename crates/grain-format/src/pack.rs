//! Écriture d'un `.grain` à partir d'un dossier.

use crate::{check, hex, json, path, Grain, Severity};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let failed = |e: io::Error| format!("{} : {e}", dir.display());
    for entry in fs::read_dir(dir).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let file = entry.path();
        // Finder en dépose partout.
        if entry.file_name() == ".DS_Store" {
            continue;
        }
        // `file_type` ne suit pas les liens : un lien ferait entrer un fichier d'ailleurs.
        let kind = entry.file_type().map_err(failed)?;
        if kind.is_dir() {
            walk(root, &file, out)?;
        } else if kind.is_file() {
            let relative = file.strip_prefix(root).expect("sous la racine");
            let parts: Option<Vec<&str>> = relative.iter().map(|s| s.to_str()).collect();
            let name = parts.ok_or_else(|| format!("nom illisible : {}", file.display()))?.join("/");
            path::check(&name)?;
            out.push((name, file));
        } else {
            return Err(format!("{} n'est pas un fichier ordinaire", file.display()));
        }
    }
    Ok(())
}

fn digest(file: &Path) -> Result<(u64, String), String> {
    let mut hash = Sha256::new();
    let mut from = BufReader::new(File::open(file).map_err(|e| format!("{} : {e}", file.display()))?);
    let size = io::copy(&mut from, &mut hash).map_err(|e| format!("{} : {e}", file.display()))?;
    Ok((size, hex(hash.finalize())))
}

/// Fait un `.grain` d'un dossier qui en a l'arborescence. La liste des fichiers du
/// manifeste est recalculée ; le dossier n'est pas modifié. Rien n'est écrit en `out`
/// si le résultat n'est pas valide. Le même dossier donne toujours les mêmes octets.
pub fn pack(dir: &Path, out: &Path) -> Result<Grain<BufReader<File>>, String> {
    let mut files = Vec::new();
    walk(dir, dir, &mut files)?;
    files.sort();
    let at = files.iter().position(|(name, _)| name == "manifest.json").ok_or("il manque manifest.json")?;
    let (_, manifest) = files.remove(at);
    let raw = fs::read(&manifest).map_err(|e| format!("manifest.json : {e}"))?;
    let mut manifest = json::parse(&raw).map_err(|e| format!("manifest.json : {e}"))?;
    let list = files.iter().map(|(name, file)| {
        digest(file).map(|(size, hash)| json!({"path": name, "size_bytes": size, "sha256": hash}))
    });
    let list = list.collect::<Result<Vec<Value>, String>>()?;
    manifest.as_object_mut().ok_or("manifest.json : objet attendu")?.insert("files".into(), list.into());

    let mut partial = out.as_os_str().to_owned();
    partial.push(".partiel");
    let partial = PathBuf::from(partial);
    let done = write(&partial, &manifest, &files).and_then(|()| {
        let grain = open(&partial)?;
        let errors: Vec<String> =
            check(&grain).into_iter().filter(|f| f.severity == Severity::Error).map(|f| format!("  {f}")).collect();
        if !errors.is_empty() {
            return Err(format!("contenu incohérent :\n{}", errors.join("\n")));
        }
        // Fermé avant d'être renommé : Windows l'exige.
        drop(grain);
        fs::rename(&partial, out).map_err(|e| format!("{} : {e}", out.display()))
    });
    if done.is_err() {
        let _ = fs::remove_file(&partial);
    }
    done?;
    open(out)
}

/// Le même travail, sans dossier : `files` donne le chemin et le contenu de chacun. Rend
/// les octets du `.grain`, vérifiés.
pub fn assemble(mut manifest: Value, files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut list: Vec<&(String, Vec<u8>)> = files.iter().collect();
    list.sort();
    let entry = |(name, bytes): &&(String, Vec<u8>)| {
        path::check(name).map(|()| json!({"path": name, "size_bytes": bytes.len(), "sha256": hex(Sha256::digest(bytes))}))
    };
    let entries = list.iter().map(entry).collect::<Result<Vec<Value>, String>>()?;
    manifest.as_object_mut().ok_or("manifest.json : objet attendu")?.insert("files".into(), entries.into());
    let contents = list.iter().map(|(name, bytes)| (name.as_str(), || Ok(bytes.as_slice())));
    let out = write_to(Cursor::new(Vec::new()), &manifest, contents)?.into_inner();
    let grain = Grain::open(Cursor::new(&out))?;
    match check(&grain).into_iter().find(|f| f.severity == Severity::Error) {
        Some(error) => Err(format!("contenu incohérent : {error}")),
        None => Ok(out),
    }
}

fn open(file: &Path) -> Result<Grain<BufReader<File>>, String> {
    Grain::open(BufReader::new(File::open(file).map_err(|e| format!("{} : {e}", file.display()))?))
}

fn write(out: &Path, manifest: &Value, files: &[(String, PathBuf)]) -> Result<(), String> {
    let failed = |e: io::Error| format!("écriture de {} : {e}", out.display());
    let contents = files.iter().map(|(name, file)| (name.as_str(), move || File::open(file)));
    let written = write_to(BufWriter::new(File::create(out).map_err(failed)?), manifest, contents);
    written.and_then(|mut file| file.flush().map_err(|e| e.to_string())).map_err(|e| format!("écriture de {} : {e}", out.display()))
}

fn write_to<'a, W: Write + Seek, R: Read>(
    out: W,
    manifest: &Value,
    files: impl Iterator<Item = (&'a str, impl FnOnce() -> io::Result<R>)>,
) -> Result<W, String> {
    let failed = |e: io::Error| e.to_string();
    let zipped = |e: zip::result::ZipError| e.to_string();
    let options = SimpleFileOptions::default().last_modified_time(DateTime::default()).unix_permissions(0o644);
    let packed = options.compression_method(CompressionMethod::Deflated);
    let mut zip = ZipWriter::new(out);
    zip.start_file("manifest.json", packed).map_err(zipped)?;
    serde_json::to_writer_pretty(&mut zip, manifest).map_err(|e| e.to_string())?;
    for (name, content) in files {
        // Un ballon ne se compresse presque pas : tel quel, il se lit plus vite.
        let method = if name.ends_with(".npy") { options.compression_method(CompressionMethod::Stored) } else { packed };
        zip.start_file(name, method.large_file(true)).map_err(zipped)?;
        io::copy(&mut content().map_err(failed)?, &mut zip).map_err(failed)?;
    }
    zip.finish().map_err(zipped)
}
