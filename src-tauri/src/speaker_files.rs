//! Les dossiers d'enceinte sur le disque : `speaker-data/<fiche>/`, avec
//! `speaker.json`, le modèle 3D, les ballons et un fichier par relevé dans `measurements/`.
//!
//! Retirer un relevé laisse son fichier sur le disque : annuler le retrouve, et
//! une mesure prise sur le terrain ne disparaît pas d'un clic.

use crate::equipment;
use crate::persistence;
use crate::seed;
use grain_format::Grain;
use grappe_acoustics::{BalloonLibrary, Balloons, Directivity};
use grappe_core::cabinet::CabinetModel;
use grappe_core::equipment::{Equipment, Folder};
use grappe_loudspeaker::set::{Reader, Set};
use grappe_core::view::Subject;
use grappe_core::project::MAX_FILE_BYTES;
use grappe_loudspeaker::{check_id, BalloonFile, Mesh, SpeakerData};
use grappe_core::speaker::SpeakerModel;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::AppHandle;

/// Modèles 3D que l'éditeur sait afficher.
pub const MESH_EXTENSIONS: [&str; 3] = ["stl", "3mf", "glb"];

/// Donne la fiche de cette enceinte, où qu'elle soit rangée.
pub fn with_subject<T>(
    app: &AppHandle,
    id: &str,
    run: impl FnOnce(&Subject) -> Result<T, String>,
) -> Result<T, String> {
    if let Some(s) = persistence::list::<SpeakerModel>(app)?.iter().find(|s| s.id == id) {
        return run(&Subject::Speaker(s));
    }
    match persistence::list::<CabinetModel>(app)?.iter().find(|c| c.id == id) {
        Some(c) => run(&Subject::Cabinet(c)),
        None => Err("cette enceinte n'est plus dans la bibliothèque".into()),
    }
}

fn root(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(persistence::data_dir(app)?.join("speaker-data"))
}

fn dir(app: &AppHandle, speaker_id: &str) -> Result<PathBuf, String> {
    check_id(speaker_id)?;
    Ok(root(app)?.join(speaker_id))
}

/// Écrit à côté puis renomme : une coupure ne laisse pas un fichier tronqué. Le nom
/// provisoire ne sert qu'une fois : deux écritures simultanées ne se gênent pas.
pub fn write(path: &Path, content: impl FnOnce(&mut BufWriter<File>) -> Result<(), String>) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("écriture de {} : {e}", path.display());
    fs::create_dir_all(path.parent().expect("un fichier dans un dossier")).map_err(failed)?;
    let mut name = path.file_name().expect("un nom de fichier").to_owned();
    static NEXT: AtomicU64 = AtomicU64::new(0);
    name.push(format!(".{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let draft = path.with_file_name(name);
    let written = File::create(&draft).map_err(failed).and_then(|file| {
        let mut file = BufWriter::new(file);
        content(&mut file)?;
        file.flush().map_err(failed)
    });
    if let Err(e) = written.and_then(|()| fs::rename(&draft, path).map_err(failed)) {
        let _ = fs::remove_file(&draft);
        return Err(e);
    }
    Ok(())
}

pub fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    write(path, |file| file.write_all(bytes).map_err(|e| e.to_string()))
}

pub fn load(app: &AppHandle, speaker_id: &str) -> Result<SpeakerData, String> {
    let path = dir(app, speaker_id)?.join("speaker.json");
    if !path.exists() {
        return with_subject(app, speaker_id, |s| Ok(s.new_data()));
    }
    let raw = fs::read_to_string(&path).map_err(|e| format!("{} : {e}", path.display()))?;
    let data: SpeakerData =
        serde_json::from_str(&raw).map_err(|e| format!("{} illisible : {e}", path.display()))?;
    data.check()?;
    Ok(data)
}

pub fn save(app: &AppHandle, data: &SpeakerData) -> Result<(), String> {
    data.check()?;
    let raw = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
    write_bytes(&dir(app, &data.speaker_id)?.join("speaker.json"), raw.as_bytes())
}

pub fn set_path(app: &AppHandle, speaker_id: &str, id: &str) -> Result<PathBuf, String> {
    check_id(id)?;
    Ok(dir(app, speaker_id)?.join("measurements").join(format!("{id}.set")))
}

pub fn save_set(app: &AppHandle, speaker_id: &str, id: &str, set: &Set) -> Result<(), String> {
    write(&set_path(app, speaker_id, id)?, |file| set.write(file))
}

pub fn open_set(app: &AppHandle, speaker_id: &str, id: &str) -> Result<Reader<File>, String> {
    let path = set_path(app, speaker_id, id)?;
    let file = File::open(&path).map_err(|e| format!("relevé {} : {e}", path.display()))?;
    Reader::open(file)
}

/// Les prises de l'assistant de mesure, brutes.
pub fn captures_dir(app: &AppHandle, speaker_id: &str) -> Result<PathBuf, String> {
    Ok(dir(app, speaker_id)?.join("captures"))
}

pub fn capture_dir(app: &AppHandle, speaker_id: &str, id: &str) -> Result<PathBuf, String> {
    check_id(id)?;
    Ok(captures_dir(app, speaker_id)?.join(id))
}

fn stamp() -> Result<u128, String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map(|t| t.as_millis()).map_err(|e| e.to_string())
}

pub fn balloons_path(app: &AppHandle, speaker_id: &str, file: &str) -> Result<PathBuf, String> {
    check_id(file)?;
    Ok(dir(app, speaker_id)?.join(file))
}

/// Ouvre un `.grain` à ballons et dit ce qu'on peut en faire. Une variante que le calcul
/// ne sait pas lire n'est pas proposée.
fn examine_balloons(bytes: &[u8], source: String) -> Result<BalloonFile, String> {
    let mut grain = Grain::open(Cursor::new(bytes)).map_err(|e| {
        let parts = grappe_core::parts::read(Cursor::new(bytes), |_, _| Ok(())).is_ok();
        if parts { "ce fichier contient des pièces, pas des ballons : importe-le depuis la bibliothèque".into() } else { e }
    })?;
    let all = Directivity::variants(&grain);
    let mut read = |variant: Option<&str>| Directivity::load(&mut grain, variant);
    let (first, variants) = if all.is_empty() {
        (read(None)?, all)
    } else {
        let (mut good, mut why) = (Vec::new(), String::new());
        for v in all {
            match read(Some(&v)) {
                Ok(d) => good.push((v, d)),
                Err(e) => why = e,
            }
        }
        let first = good.first().ok_or(why)?.1.clone();
        (first, good.into_iter().map(|g| g.0).collect())
    };
    Ok(BalloonFile {
        file: String::new(),
        source,
        variant: variants.first().cloned(),
        variants,
        band_hz: first.band_hz(),
        synthetic: first.is_synthetic(),
        made_from: None,
    })
}

/// Vérifie un `.grain` à ballons et le copie dans le dossier. Comme pour un modèle 3D, un
/// nouveau nom à chaque fois : annuler retrouve le précédent.
pub fn add_balloons(app: &AppHandle, speaker_id: &str, source: &Path) -> Result<BalloonFile, String> {
    let failed = |e: std::io::Error| format!("{} : {e}", source.display());
    if fs::metadata(source).map_err(failed)?.len() > MAX_FILE_BYTES {
        return Err(format!("ce fichier dépasse {} Mo, la limite d'un fichier de projet", MAX_FILE_BYTES >> 20));
    }
    let bytes = fs::read(source).map_err(failed)?;
    let name = source.file_name().unwrap_or_default().to_string_lossy().into_owned();
    store_balloons(app, speaker_id, &bytes, name)
}

/// Range un `.grain` à ballons, vérifié, dans le dossier. `source` : ce qu'on dit de son origine.
pub fn store_balloons(app: &AppHandle, speaker_id: &str, bytes: &[u8], source: String) -> Result<BalloonFile, String> {
    let found = examine_balloons(bytes, source)?;
    let file = format!("balloons-{}.grain", stamp()?);
    write_bytes(&balloons_path(app, speaker_id, &file)?, bytes)?;
    Ok(BalloonFile { file, ..found })
}

/// Fabrique le ballon d'une enceinte à partir de sa fiche et de ses relevés, et le range dans
/// son dossier. `data` n'est pas modifié : c'est à l'appelant d'y mettre le résultat.
pub fn make_balloon(app: &AppHandle, subject: &Subject, data: &SpeakerData) -> Result<BalloonFile, String> {
    let id = subject.id();
    let (made, bytes) = subject.make_balloon(data, |set| {
        let mut file = open_set(app, id, &set.id)?;
        file.for_balloon(set)
    })?;
    let path = balloons_path(app, id, &made.file)?;
    if !path.exists() {
        write_bytes(&path, &bytes)?;
    }
    Ok(made)
}

/// Les derniers ballons montrés par l'éditeur : changer de distance ne refabrique rien.
#[derive(Default)]
pub struct ShownBalloons(Mutex<Option<(String, Balloons)>>);

impl ShownBalloons {
    /// Ce que la prédiction lira de l'enceinte telle qu'éditée. Rien n'est enregistré.
    pub fn load(&self, app: &AppHandle, subject: &Subject, data: &SpeakerData) -> Result<Balloons, String> {
        let id = subject.id();
        let imported = data.balloons.as_ref().filter(|b| b.made_from.is_none());
        let key = format!("{id} {} {:?}", subject.balloon_basis(data)?, imported.map(|b| (&b.file, &b.variant)));
        let mut last = self.0.lock().map_err(|e| e.to_string())?;
        if let Some((_, known)) = last.as_ref().filter(|(k, _)| *k == key) {
            return Ok(known.clone());
        }
        let imported = imported.map(|b| {
            let path = balloons_path(app, id, &b.file)?;
            let file = File::open(&path).map_err(|e| format!("{} : {e}", path.display()))?;
            Directivity::load(&mut Grain::open(BufReader::new(file))?, b.variant.as_deref()).map(Arc::new)
        }).transpose()?;
        let (_, bytes) = subject.make_balloon(data, |set| {
            let mut file = open_set(app, id, &set.id)?;
            file.for_balloon(set)
        })?;
        let balloons = Balloons { imported, made: Arc::new(Directivity::read(&bytes)?) };
        *last = Some((key, balloons.clone()));
        Ok(balloons)
    }
}

/// Donne un ballon aux enceintes de la bibliothèque qui en attendent un. Un ballon importé
/// n'est pas touché.
fn give_balloons(app: &AppHandle, problems: &mut Vec<String>) -> Result<(), String> {
    for subject in equipment::library(app)?.subjects() {
        let one = || -> Result<(), String> {
            let id = subject.id();
            let mut data = load(app, id)?;
            if !subject.wants_balloon(&data) {
                return Ok(());
            }
            let old = data.balloons.replace(make_balloon(app, &subject, &data)?);
            save(app, &data)?;
            // Aucun éditeur n'est ouvert au lancement : l'ancien, fabriqué lui aussi, ne sert plus.
            if let Some(old) = old.filter(|o| data.balloons.as_ref().is_some_and(|b| b.file != o.file)) {
                let _ = fs::remove_file(balloons_path(app, id, &old.file)?);
            }
            Ok(())
        };
        if let Err(e) = one() {
            problems.push(format!("ballon de {} : {e}", subject.name()));
        }
    }
    Ok(())
}

/// Copie un modèle 3D dans le dossier. Un nouveau nom à chaque fois : annuler
/// retrouve le modèle précédent.
pub fn add_mesh(app: &AppHandle, speaker_id: &str, source: &Path) -> Result<String, String> {
    let extension = source.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !MESH_EXTENSIONS.contains(&extension.as_str()) {
        return Err("modèle 3D : fichier STL, 3MF ou GLB attendu".into());
    }
    let bytes = fs::read(source).map_err(|e| format!("{} : {e}", source.display()))?;
    store_mesh(app, speaker_id, &extension, &bytes)
}

pub fn store_mesh(app: &AppHandle, speaker_id: &str, extension: &str, bytes: &[u8]) -> Result<String, String> {
    let name = format!("model-{}.{extension}", stamp()?);
    write_bytes(&dir(app, speaker_id)?.join(&name), bytes)?;
    Ok(name)
}

/// Les autres enceintes qui ont un modèle 3D : identifiant et nom.
pub fn with_mesh(app: &AppHandle, except: &str) -> Result<Vec<(String, String)>, String> {
    let speakers = persistence::list::<SpeakerModel>(app)?.into_iter().map(|s| (s.id, s.name));
    let cabinets = persistence::list::<CabinetModel>(app)?.into_iter().map(|c| (c.id, c.name));
    let has_mesh = |id: &str| load(app, id).is_ok_and(|d| d.mesh.is_some());
    let mut out: Vec<_> = speakers.chain(cabinets).filter(|(id, _)| id != except && has_mesh(id)).collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    Ok(out)
}

/// Copie le modèle 3D d'une autre enceinte, pose comprise. Chacune garde le sien :
/// le remplacer sur l'une ne change pas l'autre.
pub fn copy_mesh(app: &AppHandle, speaker_id: &str, from: &str) -> Result<Mesh, String> {
    let mesh = load(app, from)?.mesh.ok_or("cette enceinte n'a plus de modèle 3D")?;
    let file = add_mesh(app, speaker_id, &dir(app, from)?.join(&mesh.file))?;
    Ok(Mesh { file, ..mesh })
}

/// Copie le dossier d'une enceinte pour son double : modèle 3D, origines, relevés et ballons.
/// Les prises de l'assistant de mesure restent avec l'original.
pub fn copy_folder(app: &AppHandle, from: &str, to: &str) -> Result<(), String> {
    let data = SpeakerData { speaker_id: to.into(), ..load(app, from)? };
    let [from_dir, to_dir] = [dir(app, from)?, dir(app, to)?];
    let sets = data.measurements.iter().map(|m| format!("measurements/{}.set", m.id));
    let others = data.mesh.iter().map(|m| m.file.clone()).chain(data.balloons.iter().map(|b| b.file.clone()));
    for file in sets.chain(others) {
        let target = to_dir.join(&file);
        fs::create_dir_all(target.parent().expect("un fichier dans un dossier")).map_err(|e| e.to_string())?;
        fs::copy(from_dir.join(&file), target).map_err(|e| format!("copie de {file} : {e}"))?;
    }
    save(app, &data)
}

pub fn mesh_path(app: &AppHandle, speaker_id: &str, file: &str) -> Result<PathBuf, String> {
    check_id(file)?;
    Ok(dir(app, speaker_id)?.join(file))
}

/// Où vont les fichiers d'un dossier complet, avec leur empreinte.
pub fn places(app: &AppHandle, folder: &Folder) -> Result<Vec<(String, PathBuf)>, String> {
    let id = &folder.data.speaker_id;
    let mut out = Vec::new();
    for (set, hash) in &folder.sets {
        out.push((hash.clone(), set_path(app, id, set)?));
    }
    if let (Some(mesh), Some(embedded)) = (&folder.data.mesh, &folder.mesh) {
        out.push((embedded.source.clone(), mesh_path(app, id, &mesh.file)?));
    }
    if let (Some(balloons), Some(hash)) = (&folder.data.balloons, &folder.balloons) {
        out.push((hash.clone(), balloons_path(app, id, &balloons.file)?));
    }
    Ok(out)
}

pub fn read_mesh(app: &AppHandle, speaker_id: &str, file: &str) -> Result<Vec<u8>, String> {
    let path = mesh_path(app, speaker_id, file)?;
    fs::read(&path).map_err(|e| format!("modèle 3D {} : {e}", path.display()))
}

/// Relevé livré par une version passée puis reconnu faux : une courbe au bord du
/// secteur, dont le niveau n'était pas ramené à l'axe.
const WRONG_SET: &str = "guide-20deg-bord";
/// Modèle livré sans ses couleurs, remplacé à la même pose.
const COLOURLESS_MESH: &str = "sa303-1.glb";

/// Ajoute au dossier ce que cette version livre et qui n'y a jamais été installé.
/// Un relevé livré que l'utilisateur a retiré ne revient donc pas.
fn merge(data: &mut SpeakerData, shipped: SpeakerData, installed: &mut Vec<String>) -> bool {
    let sets = data.measurements.len();
    data.measurements.retain(|m| m.id != WRONG_SET);
    let mut changed = data.measurements.len() != sets;
    if let (Some(mine), Some(new)) = (&mut data.mesh, &shipped.mesh) {
        if mine.file == COLOURLESS_MESH {
            mine.file = new.file.clone();
            changed = true;
        }
    }
    let mut is_new = |id: &str| {
        let new = !installed.iter().any(|i| i == id);
        if new {
            installed.push(id.into());
        }
        new
    };
    for mut set in shipped.measurements {
        if is_new(&set.id) && data.measurements.iter().all(|m| m.id != set.id) {
            if data.origins.iter().all(|o| o.id != set.origin_id) {
                set.origin_id = data.origins[0].id.clone();
            }
            data.measurements.push(set);
            changed = true;
        }
    }
    if let Some(mesh) = shipped.mesh {
        if is_new(&mesh.file) && data.mesh.is_none() {
            data.mesh = Some(mesh);
            changed = true;
        }
    }
    changed
}

/// Un fichier commun à plusieurs enceintes : embarqué une fois, copié chez chacune.
fn shared(file: &str) -> Option<&'static [u8]> {
    seed::speaker_data_files().iter().find(|(path, _)| path.strip_prefix("shared/") == Some(file)).map(|f| f.1)
}

/// Installe les dossiers livrés avec le logiciel, à chaque lancement, sans rien
/// écraser de ce que l'utilisateur y a mis.
pub fn install_shipped(app: &AppHandle) -> Result<(), String> {
    let manifest = root(app)?.join("shipped.json");
    let mut installed: BTreeMap<String, Vec<String>> =
        fs::read_to_string(&manifest).ok().and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default();
    let before = installed.clone();
    let mut problems = Vec::new();
    for (path, bytes) in seed::speaker_data_files() {
        let Some((speaker_id, file)) = path.split_once('/').filter(|p| p.0 != "shared") else { continue };
        let mut install = || -> Result<(), String> {
            if file != "speaker.json" {
                let target = dir(app, speaker_id)?.join(file);
                return if target.exists() { Ok(()) } else { write_bytes(&target, bytes) };
            }
            let shipped: SpeakerData = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
            if let Some(mesh) = &shipped.mesh {
                let target = dir(app, speaker_id)?.join(&mesh.file);
                if let (false, Some(bytes)) = (target.exists(), shared(&mesh.file)) {
                    write_bytes(&target, bytes)?;
                }
            }
            let mut data = load(app, speaker_id)?;
            let mut known = installed.get(speaker_id).cloned().unwrap_or_default();
            if merge(&mut data, shipped, &mut known) {
                save(app, &data)?;
            }
            installed.insert(speaker_id.into(), known);
            Ok(())
        };
        if let Err(e) = install() {
            problems.push(format!("{path} : {e}"));
        }
    }
    if let Err(e) = give_balloons(app, &mut problems) {
        problems.push(e);
    }
    if installed != before {
        write_bytes(&manifest, &serde_json::to_vec_pretty(&installed).map_err(|e| e.to_string())?)?;
    }
    if problems.is_empty() { Ok(()) } else { Err(problems.join(" ; ")) }
}

/// Les ballons d'un projet, lus et gardés tant qu'il s'en sert : les relire à chaque réglage
/// coûterait plus que le calcul.
#[derive(Default)]
pub struct BalloonCache(Mutex<HashMap<BalloonKey, Result<Arc<Directivity>, String>>>);

/// Empreinte du fichier, et variante.
type BalloonKey = (String, Option<String>);

impl BalloonCache {
    /// Les ballons de chaque enceinte de `own`, fabriqués d'abord s'ils manquent.
    pub fn load(&self, app: &AppHandle, own: &mut Equipment) -> Result<BalloonLibrary, String> {
        let mut out = BalloonLibrary { problems: equipment::give_balloons(app, own), ..Default::default() };
        let mut cache = self.0.lock().map_err(|e| e.to_string())?;
        let mut used = HashSet::new();
        let mut read = |hash: &str, variant: Option<&String>| {
            let key = (hash.to_string(), variant.cloned());
            used.insert(key.clone());
            let loaded = cache.entry(key).or_insert_with_key(|(hash, variant)| {
                let mut grain = Grain::open(BufReader::new(equipment::open(app, hash)?))?;
                Directivity::load(&mut grain, variant.as_deref()).map(Arc::new)
            });
            loaded.clone()
        };
        for subject in own.subjects() {
            // Sans ballon, elle a déjà son erreur : fiche incomplète, ou fabrication impossible.
            let Some(folder) = own.folder(subject.id()) else { continue };
            let (Some(file), Some(hash)) = (&folder.data.balloons, &folder.balloons) else { continue };
            let mut one = || -> Result<Balloons, String> {
                if file.made_from.is_some() {
                    return Ok(Balloons { imported: None, made: read(hash, None)? });
                }
                let (_, base) = equipment::made_balloon(app, &subject, &folder.data, &folder.sets)?;
                let made = read(&base, None)?;
                let imported = read(hash, file.variant.as_ref())
                    .inspect_err(|e| out.problems.push(format!("{} : {e}. Le ballon fabriqué d'après la fiche le remplace", subject.name())))
                    .ok();
                Ok(Balloons { imported, made })
            };
            match one() {
                Ok(b) => drop(out.speakers.insert(subject.id().into(), b)),
                Err(e) => out.problems.push(format!("{} : {e}", subject.name())),
            }
        }
        // Un ballon pèse des dizaines de mégaoctets : on ne garde que ceux de ce projet.
        // Une lecture ratée se retente au calcul suivant.
        cache.retain(|key, read| read.is_ok() && used.contains(key));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grappe_acoustics::source::Pattern;
    use grappe_acoustics::Measured;

    /// Au démarrage, plusieurs calculs rangent le même relevé au même moment.
    #[test]
    fn the_same_file_can_be_written_by_several_commands_at_once() {
        let dir = std::env::temp_dir().join(format!("ecritures-{}", std::process::id()));
        let path = dir.join("releve");
        let bytes = vec![7u8; 200_000];
        for _ in 0..30 {
            std::thread::scope(|scope| {
                let all: Vec<_> = (0..8).map(|_| scope.spawn(|| write_bytes(&path, &bytes))).collect();
                all.into_iter().for_each(|one| one.join().unwrap().unwrap());
            });
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "aucun fichier provisoire ne reste");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_a_grain_with_balloons_is_accepted() {
        let out = std::env::temp_dir().join(format!("ballons-{}.grain", std::process::id()));
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/grain/exemples");
        let examine = |name: &str| {
            grain_format::pack(&examples.join(name), &out).unwrap();
            examine_balloons(&fs::read(&out).unwrap(), name.into())
        };
        let found = examine("enceinte").unwrap();
        assert_eq!((found.variant.as_deref(), found.variants.len(), found.synthetic), (Some("isophase"), 3, true));
        assert_eq!(examine("renfort-grave").unwrap().variant, None);
        assert!(examine("bumper").unwrap_err().contains("aucune source"));
        fs::remove_file(&out).unwrap();
        let mut parts = Cursor::new(Vec::new());
        let speakers = seed::builtin_speakers().into_iter().map(|s| s.model).take(1).collect();
        grappe_core::parts::write(&mut parts, &Equipment { speakers, ..Default::default() }, |_| Err("rien".into())).unwrap();
        assert!(examine_balloons(parts.get_ref(), "p".into()).unwrap_err().contains("des pièces"));
    }

    fn shipped() -> Vec<(&'static str, SpeakerData)> {
        let parse = |(path, bytes): &(&'static str, &'static [u8])| {
            let id = path.strip_suffix("/speaker.json")?;
            Some((id, serde_json::from_slice(bytes).expect("dossier livré lisible")))
        };
        seed::speaker_data_files().iter().filter_map(parse).collect()
    }

    #[test]
    fn every_shipped_folder_describes_a_shipped_speaker_and_has_its_files() {
        let files = seed::speaker_data_files();
        assert_eq!(shipped().len(), 2);
        for (id, data) in shipped() {
            data.check().unwrap();
            assert_eq!(data.speaker_id, id);
            let sheet = seed::builtin_speakers().into_iter().find(|s| s.id == id).expect("fiche livrée");
            let pattern = Pattern::from_speaker(&sheet.model.acoustics).unwrap().0;
            let measured = Measured::new(pattern, &data, |set| {
                let path = format!("{id}/measurements/{}.set", set.id);
                let bytes = files.iter().find(|f| f.0 == path).expect("relevé livré").1;
                let mut file = Reader::open(std::io::Cursor::new(bytes))?;
                file.for_balloon(set)
            });
            assert!(measured.unwrap().is_some(), "{id}");
            if let Some(mesh) = &data.mesh {
                assert!(files.iter().any(|f| f.0 == format!("{id}/{}", mesh.file)) || shared(&mesh.file).is_some());
            }
        }
    }

    #[test]
    fn a_shipped_set_joins_the_users_folder_once_and_stays_removed() {
        let (_, ship) = shipped().remove(0);
        let mut mine = ship.clone();
        mine.measurements.truncate(1);
        mine.measurements[0].id = "la-mienne".into();
        mine.measurements[0].origin_id = "autre".into();
        mine.origins[0].id = "autre".into();
        let mut installed = Vec::new();
        assert!(merge(&mut mine, ship.clone(), &mut installed));
        assert_eq!(mine.measurements.len(), 1 + ship.measurements.len());
        mine.check().unwrap();
        mine.measurements.truncate(1);
        assert!(!merge(&mut mine, ship, &mut installed));
        assert_eq!(mine.measurements.len(), 1);
    }

    #[test]
    fn what_an_earlier_version_shipped_wrong_is_replaced() {
        let (_, ship) = shipped().into_iter().find(|s| s.0 == "sa303-cca").unwrap();
        let mut mine = ship.clone();
        mine.measurements.truncate(1);
        mine.measurements[0].id = WRONG_SET.into();
        let mesh = mine.mesh.as_mut().unwrap();
        (mesh.file, mesh.offset_mm) = (COLOURLESS_MESH.into(), [1.0, 2.0, 3.0]);
        let mut installed = vec![WRONG_SET.into(), COLOURLESS_MESH.into()];
        assert!(merge(&mut mine, ship.clone(), &mut installed));
        assert_eq!(mine.measurements, ship.measurements);
        let mesh = mine.mesh.as_ref().unwrap();
        assert_eq!((&mesh.file, mesh.offset_mm), (&ship.mesh.as_ref().unwrap().file, [1.0, 2.0, 3.0]));
        assert!(!merge(&mut mine, ship, &mut installed));
    }
}
