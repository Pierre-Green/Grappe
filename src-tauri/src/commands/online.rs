//! Les GLL des constructeurs, rangés par marque et par version dans le dossier `gll/` du dépôt.
//! L'application lit celui du tag de sa propre version : une mise à jour de Grappe apporte donc
//! les nouveaux. En développement, elle lit celui de `main`. Hors connexion, seule cette liste manque.

use super::gll::{self, GllContent, OpenGll};
use crate::persistence;
use crate::speaker_files as files;
use grappe_acoustics::gll::Model;
use grappe_core::project::MAX_FILE_BYTES;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

const REPOSITORY: &str = "https://raw.githubusercontent.com/Pierre-Green/Grappe";
const FORMAT: u32 = 1;
const MAX_MANIFEST_BYTES: u64 = 4 << 20;
/// Écouté par `OnlineGllDialog.vue` : la part téléchargée, de 0 à 1.
const PROGRESS: &str = "gll-progress";

#[derive(Deserialize)]
struct Top {
    format: u32,
    brands: Vec<TopBrand>,
}

#[derive(Deserialize)]
struct TopBrand {
    id: String,
    name: String,
    /// Celle qu'on propose ; les précédentes restent dans le dépôt.
    version: String,
}

#[derive(Deserialize)]
struct Package {
    format: u32,
    files: Vec<PackagedFile>,
}

#[derive(Clone, Debug, Deserialize)]
struct PackagedFile {
    /// Le même d'une version à l'autre : c'est lui qui dit qu'un GLL en remplace un autre.
    id: String,
    name: String,
    file: String,
    bytes: u64,
    sha256: String,
    /// Ce qu'il contient, pour le choisir sans le télécharger.
    #[serde(default)]
    models: Vec<Model>,
    /// Cadres d'accroche dont on peut faire un bumper.
    #[serde(default)]
    bumpers: usize,
}

#[derive(Clone, Debug)]
struct Brand {
    id: String,
    name: String,
    version: String,
    files: Vec<PackagedFile>,
}

/// La dernière liste lue.
#[derive(Default)]
pub struct Catalogue(Mutex<Option<Vec<Brand>>>);

/// D'où vient un GLL ouvert depuis cette liste.
#[derive(Clone, Debug)]
pub struct Origin {
    key: String,
    version: String,
    sha256: String,
}

/// Ce qui a été importé d'un GLL en ligne, gardé dans `gll-online.json`.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Import {
    version: String,
    sha256: String,
    /// Les pièces qui en viennent.
    parts: BTreeSet<String>,
}
type Imports = BTreeMap<String, Import>;

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    New,
    Imported,
    Outdated,
}

#[derive(Serialize)]
pub struct OnlineBrand {
    id: String,
    name: String,
    version: String,
    files: Vec<OnlineFile>,
}

#[derive(Serialize)]
struct OnlineFile {
    id: String,
    name: String,
    file: String,
    bytes: u64,
    sha256: String,
    status: Status,
    models: Vec<Model>,
    bumpers: usize,
}

/// Où lire `gll/`.
enum Place {
    /// Le dossier du dépôt, pour vérifier ses manifests.
    #[cfg(test)]
    Folder(PathBuf),
    Web(reqwest::Url),
}

enum Failure {
    Absent,
    Other(String),
}

impl From<Failure> for String {
    fn from(f: Failure) -> String {
        match f {
            Failure::Absent => "un fichier annoncé manque en ligne".into(),
            Failure::Other(e) => e,
        }
    }
}

fn client() -> Result<reqwest::Client, String> {
    // Le même que la recherche de mise à jour, qui l'a peut-être déjà installé.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    // Pas de limite sur le total : un gros GLL peut être long, mais il doit avancer.
    let client = reqwest::Client::builder().user_agent("Grappe").connect_timeout(Duration::from_secs(8)).read_timeout(Duration::from_secs(20));
    client.build().map_err(|e| e.to_string())
}

impl Place {
    fn of(app: &AppHandle) -> Result<Self, String> {
        let branch = if tauri::is_dev() { "main".into() } else { format!("v{}", app.package_info().version) };
        let url = format!("{REPOSITORY}/{branch}/gll");
        url.parse().map(Self::Web).map_err(|e| format!("{url} : {e}"))
    }

    async fn read(&self, path: &[&str], limit: u64, mut progress: impl FnMut(u64)) -> Result<Vec<u8>, Failure> {
        let too_big = || Failure::Other(format!("« {} » est plus gros que prévu", path[path.len() - 1]));
        match self {
            #[cfg(test)]
            Self::Folder(root) => {
                let file = path.iter().fold(root.clone(), |p, name| p.join(name));
                let bytes = std::fs::read(&file).map_err(|e| match e.kind() {
                    std::io::ErrorKind::NotFound => Failure::Absent,
                    _ => Failure::Other(format!("{} : {e}", file.display())),
                })?;
                if bytes.len() as u64 > limit { Err(too_big()) } else { Ok(bytes) }
            }
            Self::Web(root) => {
                let failed = |e: reqwest::Error| {
                    Failure::Other(if e.is_connect() || e.is_timeout() { "pas de connexion à Internet, ou GitHub ne répond pas".into() } else { format!("le téléchargement a échoué ({e})") })
                };
                let mut url = root.clone();
                url.path_segments_mut().map_err(|()| Failure::Other("adresse invalide".into()))?.extend(path);
                let mut answer = client().map_err(Failure::Other)?.get(url).send().await.map_err(failed)?;
                if answer.status() == reqwest::StatusCode::NOT_FOUND {
                    return Err(Failure::Absent);
                }
                answer = answer.error_for_status().map_err(failed)?;
                let mut bytes = Vec::new();
                while let Some(chunk) = answer.chunk().await.map_err(failed)? {
                    bytes.extend_from_slice(&chunk);
                    if bytes.len() as u64 > limit {
                        return Err(too_big());
                    }
                    progress(bytes.len() as u64);
                }
                Ok(bytes)
            }
        }
    }

    async fn manifest<T: DeserializeOwned>(&self, path: &[&str]) -> Result<T, Failure> {
        let raw = self.read(path, MAX_MANIFEST_BYTES, |_| ()).await?;
        serde_json::from_slice(&raw).map_err(|e| Failure::Other(format!("la liste des GLL en ligne est illisible : {e}")))
    }

    /// Une version de Grappe sans dossier `gll` n'en propose aucun.
    async fn catalogue(&self) -> Result<Vec<Brand>, String> {
        let top: Top = match self.manifest(&["manifest.json"]).await {
            Err(Failure::Absent) => return Ok(vec![]),
            read => read?,
        };
        let known = |format| if format == FORMAT { Ok(()) } else { Err("la liste des GLL en ligne demande une version plus récente de Grappe".to_string()) };
        known(top.format)?;
        let mut out = Vec::new();
        for TopBrand { id, name, version } in top.brands {
            if !safe(&id) || !safe(&version) {
                return Err(format!("« {name} » : nom de dossier invalide"));
            }
            let package: Package = self.manifest(&[&id, &version, "manifest.json"]).await?;
            known(package.format)?;
            if let Some(f) = package.files.iter().find(|f| !safe(&f.file) || f.bytes > MAX_FILE_BYTES) {
                return Err(format!("« {} » : fichier invalide", f.name));
            }
            out.push(Brand { id, name, version, files: package.files });
        }
        Ok(out)
    }

    async fn gll(&self, brand: &Brand, file: &PackagedFile, progress: impl FnMut(u64)) -> Result<Vec<u8>, String> {
        let bytes = self.read(&[&brand.id, &brand.version, &file.file], file.bytes, progress).await?;
        let found: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if found != file.sha256 {
            return Err(format!("« {} » est arrivé abîmé : réessaie", file.name));
        }
        Ok(bytes)
    }
}

/// Un nom de fichier ou de dossier, et rien d'autre.
fn safe(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', ':'])
}

fn key(brand: &str, file: &str) -> String {
    format!("{brand}/{file}")
}

impl Import {
    /// Les pièces qui sont toujours dans la bibliothèque.
    fn left(&self, library: &BTreeSet<String>) -> Vec<String> {
        self.parts.intersection(library).cloned().collect()
    }
}

fn status(import: Option<&Import>, file: &PackagedFile, library: &BTreeSet<String>) -> Status {
    match import.filter(|i| !i.left(library).is_empty()) {
        None => Status::New,
        Some(i) if i.sha256 == file.sha256 => Status::Imported,
        Some(_) => Status::Outdated,
    }
}

fn imports_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(persistence::data_dir(app)?.join("gll-online.json"))
}

/// Illisible ou absent : rien n'a été importé d'ici.
fn imports(app: &AppHandle) -> Result<Imports, String> {
    Ok(std::fs::read_to_string(imports_path(app)?).ok().and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default())
}

/// Retient ce qui vient d'être importé, pour signaler la prochaine version.
pub fn remember(app: &AppHandle, origin: &Origin, parts: impl Iterator<Item = String>) -> Result<(), String> {
    let mut all = imports(app)?;
    let import = all.entry(origin.key.clone()).or_default();
    (import.version, import.sha256) = (origin.version.clone(), origin.sha256.clone());
    import.parts.extend(parts);
    let raw = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    files::write_bytes(&imports_path(app)?, raw.as_bytes())
}

/// Les GLL en ligne, et ceux qui ont changé depuis leur import. `refresh` : relire la liste.
#[tauri::command]
pub async fn list_online_gll(app: AppHandle, catalogue: State<'_, Catalogue>, refresh: bool) -> Result<Vec<OnlineBrand>, String> {
    let brands = read_catalogue(&app, &catalogue, refresh).await?;
    let (imports, library) = (imports(&app)?, gll::part_ids(&app)?);
    Ok(brands.into_iter().map(|b| {
        let files = b.files.into_iter().map(|f| {
            let status = status(imports.get(&key(&b.id, &f.id)), &f, &library);
            OnlineFile { id: f.id, name: f.name, file: f.file, bytes: f.bytes, sha256: f.sha256, status, models: f.models, bumpers: f.bumpers }
        }).collect();
        OnlineBrand { id: b.id, name: b.name, version: b.version, files }
    }).collect())
}

async fn read_catalogue(app: &AppHandle, catalogue: &Catalogue, refresh: bool) -> Result<Vec<Brand>, String> {
    let known = catalogue.0.lock().map_err(|e| e.to_string())?.clone();
    if let Some(brands) = known.filter(|_| !refresh) {
        return Ok(brands);
    }
    let brands = Place::of(app)?.catalogue().await?;
    *catalogue.0.lock().map_err(|e| e.to_string())? = Some(brands.clone());
    Ok(brands)
}

/// Télécharge un GLL de la liste, le vérifie et l'ouvre.
#[tauri::command]
pub async fn open_online_gll(app: AppHandle, catalogue: State<'_, Catalogue>, open: State<'_, OpenGll>, brand: String, file: String) -> Result<GllContent, String> {
    let brands = read_catalogue(&app, &catalogue, false).await?;
    let gone = || "ce GLL n'est plus dans la liste".to_string();
    let brand = brands.iter().find(|b| b.id == brand).ok_or_else(gone)?;
    let file = brand.files.iter().find(|f| f.id == file).ok_or_else(gone)?;
    let mut told = 0;
    let progress = |done: u64| {
        let percent = done * 100 / file.bytes.max(1);
        if percent != told {
            told = percent;
            let _ = app.emit(PROGRESS, percent as f64 / 100.0);
        }
    };
    let bytes = Place::of(&app)?.gll(brand, file, progress).await?;
    let origin = Origin { key: key(&brand.id, &file.id), version: brand.version.clone(), sha256: file.sha256.clone() };
    let library = gll::part_ids(&app)?;
    let imported = imports(&app)?.get(&origin.key).map(|i| i.left(&library)).unwrap_or_default();
    let name = file.file.clone();
    let read = tauri::async_runtime::spawn_blocking(move || gll::parse(name, bytes)).await.map_err(|e| e.to_string())??;
    gll::present(&open, read, Some(origin), imported)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::path::Path;

    fn run<T>(job: impl std::future::Future<Output = T>) -> T {
        tauri::async_runtime::block_on(job)
    }

    fn digest(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Un dossier `gll/` d'une marque et d'un fichier.
    fn folder(name: &str, bytes: &[u8]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("grappe-gll-{name}-{}", std::process::id()));
        std::fs::create_dir_all(root.join("marque/2.0")).unwrap();
        std::fs::write(root.join("manifest.json"), r#"{"format":1,"brands":[{"id":"marque","name":"Marque","version":"2.0"}]}"#).unwrap();
        let manifest = format!(r#"{{"format":1,"files":[{{"id":"k2","name":"K 2","file":"K 2 é.gll","bytes":{},"sha256":"{}"}}]}}"#, bytes.len(), digest(bytes));
        std::fs::write(root.join("marque/2.0/manifest.json"), manifest).unwrap();
        std::fs::write(root.join("marque/2.0/K 2 é.gll"), bytes).unwrap();
        root
    }

    /// Sert ce dossier comme le ferait GitHub.
    fn serve(root: PathBuf) -> reqwest::Url {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1.2.3/gll", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut asked = [0; 4096];
                let n = stream.read(&mut asked).unwrap();
                let line = String::from_utf8_lossy(&asked[..n]).split(' ').nth(1).unwrap_or_default().to_string();
                let path = line.trim_start_matches("/v1.2.3/gll/").replace("%20", " ").replace("%C3%A9", "é");
                let (status, body) = std::fs::read(root.join(path)).map_or(("404 Not Found", vec![]), |b| ("200 OK", b));
                let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(&body);
            }
        });
        url.parse().unwrap()
    }

    #[test]
    fn a_package_reads_the_same_from_the_folder_and_online() {
        let bytes = vec![7; 300_000];
        let root = folder("web", &bytes);
        for place in [Place::Web(serve(root.clone())), Place::Folder(root.clone())] {
            let brands = run(place.catalogue()).unwrap();
            assert_eq!((brands[0].version.as_str(), brands[0].files[0].name.as_str()), ("2.0", "K 2"));
            let mut done = 0;
            assert_eq!(run(place.gll(&brands[0], &brands[0].files[0], |n| done = n)).unwrap(), bytes);
            assert!(done == bytes.len() as u64 || matches!(place, Place::Folder(_)));
            // Changé après coup, plus long ou de la même taille : refusé.
            for wrong in [vec![8; bytes.len()], vec![7; bytes.len() + 1]] {
                std::fs::write(root.join("marque/2.0/K 2 é.gll"), wrong).unwrap();
                assert!(run(place.gll(&brands[0], &brands[0].files[0], |_| ())).is_err());
            }
            std::fs::write(root.join("marque/2.0/K 2 é.gll"), &bytes).unwrap();
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_version_without_packages_or_without_network_says_so() {
        let nowhere = std::env::temp_dir().join("grappe-gll-absent");
        assert!(run(Place::Folder(nowhere.clone()).catalogue()).unwrap().is_empty());
        assert!(run(Place::Web(serve(nowhere)).catalogue()).unwrap().is_empty());
        // Un port où personne ne répond.
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let error = run(Place::Web(format!("http://{closed}/gll").parse().unwrap()).catalogue()).unwrap_err();
        assert!(error.contains("pas de connexion"), "{error}");
    }

    #[test]
    fn only_a_part_still_there_gets_an_update() {
        let file = PackagedFile { id: "k2".into(), name: "K2".into(), file: "K2.gll".into(), bytes: 1, sha256: "b".into(), models: vec![], bumpers: 0 };
        let import = |sha: &str| Import { version: "1".into(), sha256: sha.into(), parts: ["p1".into(), "p2".into()].into() };
        let library: BTreeSet<String> = ["p2".to_string(), "autre".into()].into();
        assert_eq!(status(None, &file, &library), Status::New);
        assert_eq!(status(Some(&import("b")), &file, &library), Status::Imported);
        assert_eq!(status(Some(&import("a")), &file, &library), Status::Outdated);
        assert_eq!(import("a").left(&library), ["p2"]);
        assert_eq!(status(Some(&import("a")), &file, &BTreeSet::new()), Status::New, "tout a été supprimé");
    }

    #[test]
    fn a_name_never_leaves_its_folder() {
        assert!(safe("K SERIES K2.gll") && safe("4.4"));
        assert!(["", "..", "../x", "a/b", "a\\b", "C:x", ".DS_Store"].iter().all(|n| !safe(n)));
    }

    /// Le dossier du dépôt est celui que liront les applications publiées.
    #[test]
    fn the_repository_folder_opens() {
        run(Place::Folder(Path::new(env!("CARGO_MANIFEST_DIR")).join("../gll")).catalogue()).unwrap().into_iter().for_each(|b| {
            assert!(b.files.iter().all(|f| !f.models.is_empty()), "{} : lance `node scripts/gll.mjs describe`", b.name);
        });
    }
}
