//! Les chemins admis dans une archive.

/// Dossiers admis et leurs extensions.
const FOLDERS: [(&str, &[&str]); 8] = [
    ("balloons", &["npy"]),
    ("filters", &["json", "npy"]),
    ("corrections", &["json", "npy"]),
    ("sessions", &["json", "npy"]),
    ("limits", &["json"]),
    ("interfaces", &["json"]),
    ("geometry", &["glb"]),
    ("docs", &["pdf", "md", "txt", "png", "jpg", "webp"]),
];
const MAX_LENGTH: usize = 200;

/// Windows réserve ces noms, quelle que soit l'extension.
fn is_reserved(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or("").to_ascii_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
    };
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT")
}

/// Un dossier du format, ou un de ses sous-dossiers.
pub fn is_folder(path: &str) -> bool {
    let top = path.split('/').next().unwrap_or("");
    FOLDERS.iter().any(|(name, _)| *name == top) && check_segments(path).is_ok()
}

fn check_segments(path: &str) -> Result<(), String> {
    let refuse = |why: &str| Err(format!("chemin refusé, {path:?} : {why}"));
    if path.len() > MAX_LENGTH {
        return refuse("trop long");
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment.starts_with('.') || segment.ends_with('.') {
            return refuse("segment vide, ou qui commence ou finit par un point");
        }
        if !segment.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) {
            return refuse("seuls A-Z a-z 0-9 . _ - sont admis");
        }
        if is_reserved(segment) {
            return refuse("nom réservé par Windows");
        }
    }
    Ok(())
}

pub fn check(path: &str) -> Result<(), String> {
    check_segments(path)?;
    let refuse = |why: &str| Err(format!("chemin refusé, {path:?} : {why}"));
    if matches!(path, "manifest.json" | "element.json") {
        return Ok(());
    }
    let Some((folder, _)) = path.split_once('/') else { return refuse("hors des dossiers du format") };
    let Some((_, extensions)) = FOLDERS.iter().find(|(name, _)| *name == folder) else {
        return refuse("hors des dossiers du format");
    };
    match path.rsplit_once('.') {
        Some((_, extension)) if extensions.contains(&extension) => Ok(()),
        _ => refuse("type de fichier non admis dans ce dossier"),
    }
}

#[cfg(test)]
mod tests {
    use super::check;

    #[test]
    fn only_paths_of_the_format_pass() {
        for ok in ["element.json", "manifest.json", "balloons/a.npy", "docs/notice/fr.pdf"] {
            assert_eq!(check(ok), Ok(()));
        }
        for bad in [
            "", "/", "../a.npy", "balloons/../../a.npy", "/balloons/a.npy", "balloons//a.npy", "balloons/.a.npy",
            "balloons\\a.npy", "C:/a.npy", "balloons/é.npy", "balloons/a.npy ", "balloons/a.npy\0", "a.npy",
            "balloons/a.exe", "docs/a.html", "docs/a.svg", "docs/a.PDF", "geometry/a.gltf", "balloons/NUL.npy",
            "docs/com1.txt", "scripts/a.json", "balloons", "docs/a./b.pdf",
        ] {
            assert!(check(bad).is_err(), "{bad:?}");
        }
        assert!(check(&format!("docs/{}.md", "a".repeat(200))).is_err());
    }
}
