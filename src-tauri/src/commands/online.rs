//! Ce qui se télécharge : les GLL des constructeurs, dans le dossier `gll/` du dépôt, et les graines
//! (`.grain`, des pièces entières), dans `grains/`. Les deux sont rangés par marque et par version.
//! L'application lit ceux du tag de sa propre version : une mise à jour de Grappe apporte donc
//! les nouveaux. Les projets d'exemple se lisent au même endroit (`examples.rs`). En développement, elle lit ceux de `main`. Hors connexion, seule cette liste manque.

use super::gll::{self, GllContent, OpenGll};
use crate::persistence::{self, BuiltinIds};
use crate::equipment;
use crate::speaker_files as files;
use grappe_acoustics::gll::Model;
use grappe_core::project::MAX_FILE_BYTES;
use grappe_core::parts::{Incoming, Status as Known};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

const REPOSITORY: &str = "https://raw.githubusercontent.com/Pierre-Green/Grappe";
const FORMAT: u32 = 1;
const MAX_MANIFEST_BYTES: u64 = 4 << 20;
/// Écouté par `OnlineDialog.vue` : la part téléchargée, de 0 à 1.
const PROGRESS: &str = "online-progress";

/// D'où vient un fichier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Source {
    Gll,
    Grain,
}

impl Source {
    const ALL: [Self; 2] = [Self::Gll, Self::Grain];

    /// Son dossier dans le dépôt.
    fn folder(self) -> &'static str {
        match self {
            Self::Gll => "gll",
            Self::Grain => "grains",
        }
    }

    /// Le nom d'un fichier dans `gll-online.json`. Celui des GLL date d'avant les graines.
    fn key(self, brand: &str, file: &str) -> String {
        match self {
            Self::Gll => format!("{brand}/{file}"),
            Self::Grain => format!("grains/{brand}/{file}"),
        }
    }
}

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
    /// Barres de déport : une graine seulement.
    #[serde(default)]
    bars: usize,
}

#[derive(Clone, Debug)]
struct Brand {
    source: Source,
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

/// Ce qui a été importé d'un fichier en ligne, gardé dans `gll-online.json`.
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
    files: Vec<OnlineFile>,
}

#[derive(Serialize)]
struct OnlineFile {
    source: Source,
    /// Celle de son dossier : une marque peut proposer des GLL et des graines.
    version: String,
    id: String,
    name: String,
    file: String,
    bytes: u64,
    sha256: String,
    status: Status,
    models: Vec<Model>,
    bumpers: usize,
    bars: usize,
}

/// Une graine téléchargée, à ouvrir comme un fichier de l'ordinateur.
#[derive(Serialize)]
pub struct ReceivedGrain {
    path: PathBuf,
    /// Les pièces déjà prises dans cette graine, à mettre à jour.
    imported: Vec<String>,
}

/// Les graines téléchargées, en attendant qu'on dise quoi en prendre.
#[derive(Default)]
pub struct Downloads(Mutex<HashMap<PathBuf, Origin>>);

/// Où lire `gll/`, `grains/` ou `projects/`.
pub(super) enum Place {
    /// Le dossier du dépôt, pour vérifier ses manifests.
    #[cfg(test)]
    Folder(PathBuf),
    Web(reqwest::Url),
}

pub(super) enum Failure {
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
    /// `folder` : un dossier du dépôt.
    pub(super) fn of(app: &AppHandle, folder: &str) -> Result<Self, String> {
        // En développement, `GRAPPE_ONLINE` donne une autre adresse : de quoi essayer un fichier avant
        // de le pousser.
        let base = match std::env::var("GRAPPE_ONLINE") {
            Ok(other) if tauri::is_dev() => other,
            _ if tauri::is_dev() => format!("{REPOSITORY}/main"),
            _ => format!("{REPOSITORY}/v{}", app.package_info().version),
        };
        let url = format!("{base}/{folder}");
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

    pub(super) async fn manifest<T: DeserializeOwned>(&self, path: &[&str]) -> Result<T, Failure> {
        let raw = self.read(path, MAX_MANIFEST_BYTES, |_| ()).await?;
        serde_json::from_slice(&raw).map_err(|e| Failure::Other(format!("la liste en ligne est illisible : {e}")))
    }

    /// Une version de Grappe sans ce dossier ne propose rien.
    async fn catalogue(&self, source: Source) -> Result<Vec<Brand>, String> {
        let top: Top = match self.manifest(&["manifest.json"]).await {
            Err(Failure::Absent) => return Ok(vec![]),
            read => read?,
        };
        known(top.format)?;
        let mut out = Vec::new();
        for TopBrand { id, name, version } in top.brands {
            if !clean_name(&id) || !clean_name(&version) {
                return Err(format!("« {name} » : nom de dossier invalide"));
            }
            let package: Package = self.manifest(&[&id, &version, "manifest.json"]).await?;
            known(package.format)?;
            if let Some(f) = package.files.iter().find(|f| !clean_name(&f.file) || f.bytes > MAX_FILE_BYTES) {
                return Err(format!("« {} » : fichier invalide", f.name));
            }
            out.push(Brand { source, id, name, version, files: package.files });
        }
        Ok(out)
    }

    async fn file(&self, brand: &Brand, file: &PackagedFile, progress: impl FnMut(u64)) -> Result<Vec<u8>, String> {
        self.download(&[&brand.id, &brand.version, &file.file], &file.name, file.bytes, &file.sha256, progress).await
    }

    /// Lit un fichier annoncé, et vérifie que c'est bien lui.
    pub(super) async fn download(&self, path: &[&str], name: &str, size: u64, sha256: &str, progress: impl FnMut(u64)) -> Result<Vec<u8>, String> {
        let bytes = self.read(path, size, progress).await?;
        let found: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        if found != sha256 {
            return Err(format!("« {name} » est arrivé abîmé : réessaie"));
        }
        Ok(bytes)
    }
}

/// Le format d'un manifest.
pub(super) fn known(format: u32) -> Result<(), String> {
    if format == FORMAT { Ok(()) } else { Err("la liste en ligne demande une version plus récente de Grappe".into()) }
}

/// Dit à l'interface où en est un téléchargement, à chaque pour cent.
pub(super) fn teller<'a>(app: &'a AppHandle, event: &'static str, bytes: u64) -> impl FnMut(u64) + 'a {
    let mut told = 0;
    move |done| {
        let percent = done * 100 / bytes.max(1);
        if percent != told {
            told = percent;
            let _ = app.emit(event, percent as f64 / 100.0);
        }
    }
}

/// Un nom de fichier ou de dossier, et rien d'autre.
pub(super) fn clean_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', ':'])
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

/// L'enceinte qui dit que la SA303 était livrée avec le logiciel, jusqu'à la 0.9.0.
pub const FORMERLY_SHIPPED: &str = "sa303-isophase";

/// La graine qui a les mêmes fiches que celles que livraient ces versions.
fn shipped_origin() -> Origin {
    Origin {
        key: Source::Grain.key("sound-agency", "sa303"),
        version: "1.0".into(),
        sha256: "a2a8500dcb76af081ddfdb66c37793e535571a364b02b301a80057f00d83fb9e".into(),
    }
}

/// Ce que ces versions avaient installé compte comme téléchargé. `shipped` : leur manifeste.
pub fn adopt_shipped(app: &AppHandle, shipped: &BuiltinIds) -> Result<(), String> {
    use persistence::EntityKind::{BumperBars, Bumpers, Speakers};
    let parts = [Speakers, Bumpers, BumperBars].iter().filter_map(|k| shipped.get(k)).flatten().cloned();
    remember(app, &shipped_origin(), parts)
}

/// Les identifiants de toutes les pièces de la bibliothèque.
fn part_ids(app: &AppHandle) -> Result<BTreeSet<String>, String> {
    let library = equipment::library(app)?;
    let sheets = library.speakers.into_iter().map(|p| p.id).chain(library.cabinets.into_iter().map(|p| p.id));
    Ok(sheets.chain(library.bumpers.into_iter().map(|p| p.id)).chain(library.bumper_bars.into_iter().map(|p| p.id)).collect())
}

/// Une marque présente dans les deux dossiers n'apparaît qu'une fois, par ordre alphabétique.
fn shown(brands: Vec<Brand>, imports: &Imports, library: &BTreeSet<String>) -> Vec<OnlineBrand> {
    let mut out: Vec<OnlineBrand> = Vec::new();
    for Brand { source, id, name, version, files } in brands {
        let files = files.into_iter().map(|f| OnlineFile {
            status: status(imports.get(&source.key(&id, &f.id)), &f, library),
            source, version: version.clone(), id: f.id, name: f.name, file: f.file, bytes: f.bytes, sha256: f.sha256,
            models: f.models, bumpers: f.bumpers, bars: f.bars,
        });
        match out.iter_mut().find(|b| b.id == id) {
            Some(known) => known.files.extend(files),
            None => out.push(OnlineBrand { files: files.collect(), id, name }),
        }
    }
    out.sort_by_key(|b| b.name.to_lowercase());
    out
}

/// Ce qui se télécharge, et ce qui a changé depuis son import. `refresh` : relire la liste.
#[tauri::command]
pub async fn list_online(app: AppHandle, catalogue: State<'_, Catalogue>, refresh: bool) -> Result<Vec<OnlineBrand>, String> {
    let brands = read_catalogue(&app, &catalogue, refresh).await?;
    Ok(shown(brands, &imports(&app)?, &part_ids(&app)?))
}

async fn read_catalogue(app: &AppHandle, catalogue: &Catalogue, refresh: bool) -> Result<Vec<Brand>, String> {
    let known = catalogue.0.lock().map_err(|e| e.to_string())?.clone();
    if let Some(brands) = known.filter(|_| !refresh) {
        return Ok(brands);
    }
    let mut brands = Vec::new();
    for source in Source::ALL {
        brands.extend(Place::of(app, source.folder())?.catalogue(source).await?);
    }
    *catalogue.0.lock().map_err(|e| e.to_string())? = Some(brands.clone());
    Ok(brands)
}

/// Un fichier de la liste, téléchargé et vérifié.
struct Fetched {
    file: String,
    bytes: Vec<u8>,
    origin: Origin,
    /// Les pièces déjà prises dans ce fichier.
    imported: Vec<String>,
}

async fn fetch(app: &AppHandle, catalogue: &Catalogue, source: Source, brand: &str, file: &str) -> Result<Fetched, String> {
    let brands = read_catalogue(app, catalogue, false).await?;
    let gone = || "ce fichier n'est plus dans la liste".to_string();
    let brand = brands.iter().find(|b| b.source == source && b.id == brand).ok_or_else(gone)?;
    let file = brand.files.iter().find(|f| f.id == file).ok_or_else(gone)?;
    let bytes = Place::of(app, source.folder())?.file(brand, file, teller(app, PROGRESS, file.bytes)).await?;
    let origin = Origin { key: source.key(&brand.id, &file.id), version: brand.version.clone(), sha256: file.sha256.clone() };
    let library = part_ids(app)?;
    let imported = imports(app)?.get(&origin.key).map(|i| i.left(&library)).unwrap_or_default();
    Ok(Fetched { file: file.file.clone(), bytes, origin, imported })
}

/// Télécharge un GLL de la liste, le vérifie et l'ouvre.
#[tauri::command]
pub async fn open_online_gll(app: AppHandle, catalogue: State<'_, Catalogue>, open: State<'_, OpenGll>, brand: String, file: String) -> Result<GllContent, String> {
    let Fetched { file, bytes, origin, imported } = fetch(&app, &catalogue, Source::Gll, &brand, &file).await?;
    let read = tauri::async_runtime::spawn_blocking(move || gll::parse(file, bytes)).await.map_err(|e| e.to_string())??;
    gll::present(&open, read, Some(origin), imported)
}

fn downloads_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(persistence::data_dir(app)?.join("downloads"))
}

/// Retire les graines téléchargées puis abandonnées. Au lancement seulement : aucune n'est ouverte.
pub fn clean_downloads(app: &AppHandle) -> Result<(), String> {
    let dir = downloads_dir(app)?;
    if dir.exists() { std::fs::remove_dir_all(&dir).map_err(|e| format!("{} : {e}", dir.display())) } else { Ok(()) }
}

/// Télécharge une graine de la liste et la vérifie. Elle s'ouvre ensuite comme un fichier reçu.
#[tauri::command]
pub async fn open_online_grain(app: AppHandle, catalogue: State<'_, Catalogue>, downloads: State<'_, Downloads>, brand: String, file: String) -> Result<ReceivedGrain, String> {
    let got = fetch(&app, &catalogue, Source::Grain, &brand, &file).await?;
    // `fetch` a trouvé cette marque et ce fichier dans la liste : leurs noms sont sûrs.
    let path = downloads_dir(&app)?.join(&brand).join(&got.file);
    files::write_bytes(&path, &got.bytes)?;
    downloads.0.lock().map_err(|e| e.to_string())?.insert(path.clone(), got.origin);
    Ok(ReceivedGrain { path, imported: got.imported })
}

fn downloaded(app: &AppHandle, path: &Path) -> Option<Origin> {
    app.state::<Downloads>().0.lock().ok()?.get(path).cloned()
}

/// Une graine dont on a déjà tout, à l'identique, n'a plus rien à donner : elle compte comme importée.
pub fn recognize(app: &AppHandle, path: &Path, found: &[Incoming]) -> Result<bool, String> {
    let Some(origin) = downloaded(app, path).filter(|_| found.iter().all(|p| p.status == Known::Same)) else { return Ok(false) };
    remember(app, &origin, found.iter().map(|p| p.key.id.clone()))?;
    Ok(true)
}

/// On a dit quoi prendre de ce fichier. S'il vient d'ici, il n'est plus utile.
pub fn settled(app: &AppHandle, path: &Path, parts: impl Iterator<Item = String>) -> Result<(), String> {
    let Some(origin) = downloaded(app, path) else { return Ok(()) };
    remember(app, &origin, parts)?;
    app.state::<Downloads>().0.lock().map_err(|e| e.to_string())?.remove(path);
    std::fs::remove_file(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed::sa303;
    use std::io::{Read, Write};
    use std::net::TcpListener;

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
            let brands = run(place.catalogue(Source::Gll)).unwrap();
            assert_eq!((brands[0].version.as_str(), brands[0].files[0].name.as_str()), ("2.0", "K 2"));
            let mut done = 0;
            assert_eq!(run(place.file(&brands[0], &brands[0].files[0], |n| done = n)).unwrap(), bytes);
            assert!(done == bytes.len() as u64 || matches!(place, Place::Folder(_)));
            // Changé après coup, plus long ou de la même taille : refusé.
            for wrong in [vec![8; bytes.len()], vec![7; bytes.len() + 1]] {
                std::fs::write(root.join("marque/2.0/K 2 é.gll"), wrong).unwrap();
                assert!(run(place.file(&brands[0], &brands[0].files[0], |_| ())).is_err());
            }
            std::fs::write(root.join("marque/2.0/K 2 é.gll"), &bytes).unwrap();
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_version_without_packages_or_without_network_says_so() {
        let nowhere = std::env::temp_dir().join("grappe-gll-absent");
        assert!(run(Place::Folder(nowhere.clone()).catalogue(Source::Gll)).unwrap().is_empty());
        assert!(run(Place::Web(serve(nowhere)).catalogue(Source::Gll)).unwrap().is_empty());
        // Un port où personne ne répond.
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let error = run(Place::Web(format!("http://{closed}/gll").parse().unwrap()).catalogue(Source::Gll)).unwrap_err();
        assert!(error.contains("pas de connexion"), "{error}");
    }

    #[test]
    fn only_a_part_still_there_gets_an_update() {
        let file = PackagedFile { id: "k2".into(), name: "K2".into(), file: "K2.gll".into(), bytes: 1, sha256: "b".into(), models: vec![], bumpers: 0, bars: 0 };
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
        assert!(clean_name("K SERIES K2.gll") && clean_name("4.4"));
        assert!(["", "..", "../x", "a/b", "a\\b", "C:x", ".DS_Store"].iter().all(|n| !clean_name(n)));
    }

    fn repository(source: Source) -> Place {
        Place::Folder(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(source.folder()))
    }

    /// Les dossiers du dépôt sont ceux que liront les applications publiées.
    #[test]
    fn the_repository_folders_open() {
        for source in Source::ALL {
            let brands = run(repository(source).catalogue(source)).unwrap();
            assert!(!brands.is_empty());
            for f in brands.iter().flat_map(|b| &b.files) {
                assert!(!f.models.is_empty() || f.bumpers + f.bars > 0, "{} : lance `node scripts/online.mjs {} describe`", f.name, source.folder());
            }
        }
    }

    #[test]
    fn a_brand_with_both_sources_is_shown_once() {
        let file = |id: &str| PackagedFile { id: id.into(), name: id.into(), file: id.into(), bytes: 1, sha256: "a".into(), models: vec![], bumpers: 0, bars: 0 };
        let brand = |source, id: &str, name: &str, version: &str| Brand { source, id: id.into(), name: name.into(), version: version.into(), files: vec![file("k2")] };
        let all = vec![brand(Source::Gll, "z", "Zed", "17"), brand(Source::Gll, "a", "abc", "3"), brand(Source::Grain, "z", "Zed", "1.0")];
        // Le même nom dans les deux dossiers : seule la graine a été importée.
        let imports = Imports::from([(Source::Grain.key("z", "k2"), Import { sha256: "a".into(), parts: ["p".into()].into(), ..Default::default() })]);
        let shown = shown(all, &imports, &["p".to_string()].into());
        assert_eq!(shown.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["abc", "Zed"]);
        let of: Vec<_> = shown[1].files.iter().map(|f| (f.source, f.version.as_str(), &f.status)).collect();
        assert_eq!(of, [(Source::Gll, "17", &Status::New), (Source::Grain, "1.0", &Status::Imported)]);
    }

    /// La SA303 n'est plus dans l'application : sa graine la donne entière, telle que la décrit
    /// `pieces/sa303`, et celle que livrait la 0.9.0 est reconnue.
    #[test]
    fn the_sa303_grain_is_the_one_described_here() {
        let place = repository(Source::Grain);
        let brands = run(place.catalogue(Source::Grain)).unwrap();
        let brand = brands.iter().find(|b| b.id == "sound-agency").unwrap();
        let file = brand.files.iter().find(|f| f.id == "sa303").unwrap();
        let bytes = run(place.file(brand, file, |_| ())).unwrap();
        let got = grappe_core::parts::read(std::io::Cursor::new(bytes), |_, _| Ok(())).unwrap();
        let hint = "refais la graine : voir grains/README.md";
        assert_eq!(got.speakers, sa303::speakers(), "{hint}");
        assert_eq!((got.bumpers, got.bumper_bars), (sa303::bumpers(), sa303::bars()), "{hint}");
        assert!(got.folders.len() == 2 && got.folders.iter().all(|f| f.balloons.is_some() && f.mesh.is_some()));
        assert!(got.speakers.iter().any(|s| s.id == FORMERLY_SHIPPED));

        let first: Package = run(place.manifest(&["sound-agency", "1.0", "manifest.json"])).ok().unwrap();
        let Origin { key, version, sha256 } = shipped_origin();
        assert_eq!((key, version), (Source::Grain.key(&brand.id, &file.id), "1.0".into()));
        assert_eq!(sha256, first.files[0].sha256);
    }
}
