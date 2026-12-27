//! Le fichier projet, `.grappe` : une archive zip qui contient tout ce qu'il faut
//! pour ouvrir le projet ailleurs. `docs/format-projet.md` la décrit.
//!
//! ```text
//! project.json          la scène, ses grappes et les fiches de son matériel
//! files/<empreinte>     relevés réduits, ballons et modèles 3D allégés
//! ```

use crate::scene::Scene;
use crate::equipment::fingerprint;
use grappe_loudspeaker::check_id;
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read, Seek, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const EXTENSION: &str = "grappe";
const FORMAT: &str = "grappe";
const VERSION: u32 = 1;
const PROJECT: &str = "project.json";
/// Un fichier reçu peut annoncer n'importe quoi : au-delà, il est refusé.
pub(crate) const MAX_PROJECT_BYTES: u64 = 64 << 20;
pub const MAX_FILE_BYTES: u64 = 512 << 20;

#[derive(Serialize)]
struct Written<'a> {
    format: &'static str,
    version: u32,
    scene: &'a Scene,
}

#[derive(Deserialize)]
struct Head {
    format: String,
    version: u32,
}

#[derive(Deserialize)]
struct Content {
    scene: Scene,
}

fn parse(raw: &[u8], name: &str) -> Result<Scene, String> {
    let head: Head = serde_json::from_slice(raw).map_err(|_| "ce fichier n'est pas un projet")?;
    if head.format != FORMAT {
        return Err("ce fichier n'est pas un projet".into());
    }
    if head.version > VERSION {
        return Err("ce projet vient d'une version plus récente du logiciel : mets-le à jour pour l'ouvrir".into());
    }
    let Content { mut scene } = serde_json::from_slice(raw).map_err(|e| format!("projet abîmé : {e}"))?;
    // Celui du fichier fait foi.
    scene.name = name.into();
    // Ces identifiants peuvent devenir des noms de fichiers, et ce projet vient d'ailleurs.
    check_id(&scene.id)?;
    scene.check()?;
    Ok(scene)
}

pub(crate) fn entry(archive: &mut ZipArchive<impl Read + Seek>, path: &str, limit: u64) -> Result<Vec<u8>, String> {
    let file = archive.by_name(path).map_err(|e| format!("il manque {path} ({e})"))?;
    let mut bytes = Vec::new();
    // La taille annoncée peut mentir : on compte ce qui sort vraiment.
    file.take(limit + 1).read_to_end(&mut bytes).map_err(|e| format!("fichier abîmé, {path} : {e}"))?;
    if bytes.len() as u64 > limit {
        return Err(format!("fichier refusé : {path} est démesuré"));
    }
    Ok(bytes)
}

/// Lit un projet. `keep` reçoit chaque fichier embarqué, une fois son contenu vérifié.
pub fn read(
    source: impl Read + Seek,
    name: &str,
    mut keep: impl FnMut(&str, &[u8]) -> Result<(), String>,
) -> Result<Scene, String> {
    let mut archive = ZipArchive::new(source).map_err(|_| "ce fichier n'est pas un projet, ou il est abîmé")?;
    let scene = parse(&entry(&mut archive, PROJECT, MAX_PROJECT_BYTES)?, name)?;
    // Seuls les fichiers que le projet désigne sont lus, par leur empreinte : aucun
    // nom de l'archive ne devient un chemin.
    // Les projets d'avant emportaient aussi leurs morceaux.
    let sounds = scene.equipment.sounds.iter().map(|s| s.id.as_str());
    for hash in scene.files().into_iter().chain(sounds) {
        let path = format!("files/{hash}");
        // Un projet a pu s'écrire alors qu'un fichier manquait déjà.
        if archive.index_for_name(&path).is_none() {
            continue;
        }
        let bytes = entry(&mut archive, &path, MAX_FILE_BYTES)?;
        if fingerprint(&bytes) != hash {
            return Err(format!("projet abîmé : le contenu de {path} a changé"));
        }
        keep(hash, &bytes)?;
    }
    Ok(scene)
}

/// La scène d'un projet, sans ses fichiers.
pub fn read_scene(raw: &[u8], name: &str) -> Result<Scene, String> {
    read(Cursor::new(raw), name, |_, _| Ok(()))
}

/// Écrit le projet. `open` donne un fichier embarqué ; `None` : il n'existe plus,
/// et le projet s'écrit quand même, pour ne pas perdre le reste.
pub fn write(
    target: impl Write + Seek,
    scene: &Scene,
    mut open: impl FnMut(&str) -> Result<Option<Vec<u8>>, String>,
) -> Result<(), String> {
    let failed = |e: zip::result::ZipError| format!("écriture du projet : {e}");
    let io = |e: std::io::Error| format!("écriture du projet : {e}");
    let packed = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut archive = ZipWriter::new(target);
    archive.start_file(PROJECT, packed).map_err(failed)?;
    let written = Written { format: FORMAT, version: VERSION, scene };
    serde_json::to_writer_pretty(&mut archive, &written).map_err(|e| e.to_string())?;
    for hash in scene.files() {
        if let Some(bytes) = open(hash)? {
            // Un projet s'enregistre à chaque modification : comprimer à chaque fois un
            // `.grain`, déjà comprimé, coûterait cher pour presque rien.
            let balloons = scene.equipment.folders.iter().any(|f| f.balloons.as_deref() == Some(hash));
            let options = if balloons { packed.compression_method(CompressionMethod::Stored) } else { packed };
            archive.start_file(format!("files/{hash}"), options).map_err(failed)?;
            archive.write_all(&bytes).map_err(io)?;
        }
    }
    archive.finish().map_err(failed)?.flush().map_err(io)
}
