//! Persistance JSON : un fichier par élément, rangé par famille dans le
//! dossier de données. Un fichier qui ne correspond pas au modèle courant est
//! une erreur de lecture, jamais une migration silencieuse.

use grappe_acoustics::{Material, TargetGroup};
use grappe_core::scene::Scene;
use grappe_rigging::bumper::{BumperBarModel, BumperModel};
use grappe_core::cabinet::CabinetModel;
use grappe_rigging::cluster::Cluster;
use grappe_loudspeaker::check_id;
use grappe_rigging::settings::Settings;
use grappe_core::sound::Sound;
use grappe_core::speaker::SpeakerModel;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use crate::commands::online;
use crate::seed::{self, Builtin};
use crate::speaker_files;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// Familles d'éléments persistés. Les noms sérialisés sont ceux du manifeste
/// `builtins.json` et de l'interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntityKind {
    Speakers,
    Bumpers,
    BumperBars,
    /// Plus livrées ni rangées ici : les projets possèdent leurs grappes. Le
    /// manifeste d'une version précédente les cite encore.
    Clusters,
    Targets,
    Cabinets,
    Materials,
    Scenes,
    Sounds,
}

/// Un élément persisté : un fichier `<id>.json` dans le dossier de sa famille,
/// le même nom que dans `assets/`.
pub trait Entity: Serialize + DeserializeOwned {
    const KIND: EntityKind;
    const DIR: &'static str;
    /// « Cette enceinte », « Ce bumper »… pour les messages.
    const THIS: &'static str;
    fn id(&self) -> &str;
    /// Refuse ce que le calcul ne saurait pas lire, avant de l'écrire.
    fn check(&self) -> Result<(), String> {
        Ok(())
    }
}

macro_rules! entity {
    ($model:ty, $kind:ident, $dir:literal, $this:literal $(, $check:item)?) => {
        impl Entity for $model {
            const KIND: EntityKind = EntityKind::$kind;
            const DIR: &'static str = $dir;
            const THIS: &'static str = $this;
            fn id(&self) -> &str {
                &self.id
            }
            $($check)?
        }
    };
}

entity!(SpeakerModel, Speakers, "speakers", "Cette enceinte", fn check(&self) -> Result<(), String> {
    SpeakerModel::check(self)
});
entity!(BumperModel, Bumpers, "bumpers", "Ce bumper", fn check(&self) -> Result<(), String> {
    BumperModel::check(self)
});
entity!(BumperBarModel, BumperBars, "bumper-bars", "Cette barre", fn check(&self) -> Result<(), String> {
    BumperBarModel::check(self)
});
entity!(Scene, Scenes, "scenes", "Ce projet");
entity!(TargetGroup, Targets, "targets", "Cette target", fn check(&self) -> Result<(), String> {
    TargetGroup::check(self)
});
entity!(CabinetModel, Cabinets, "cabinets", "Cette enceinte", fn check(&self) -> Result<(), String> {
    CabinetModel::check(self)
});
entity!(Material, Materials, "materials", "Ce matériau", fn check(&self) -> Result<(), String> {
    Material::check(self)
});
entity!(Sound, Sounds, "sounds", "Ce son", fn check(&self) -> Result<(), String> {
    Sound::check(self)
});

/// Le dossier de données. Il ne porte pas l'identifiant `audio.grappe.app` : macOS
/// prend un dossier en `.app` pour une application.
const DATA_DIR: &str = "Grappe";
/// Celui d'avant, quand l'application s'appelait SA303.
const FORMER_DATA_DIR: &str = "com.pierre.sa303";

fn data_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.with_file_name(DATA_DIR))
}

pub fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = data_path(app)?;
    ensure_dir(&dir)?;
    Ok(dir)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let path = entry?.path();
        let target = to.join(path.file_name().expect("une entrée de dossier a un nom"));
        if path.is_dir() {
            copy_dir(&path, &target)?;
        } else {
            fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

/// Reprend une seule fois, par copie, les données de l'ancienne application. L'ancien
/// dossier reste intact. La copie se fait à côté puis prend son nom : interrompue,
/// elle recommence au lancement suivant.
fn take_over_former_data(data: &Path) -> Result<(), String> {
    let former = data.with_file_name(FORMER_DATA_DIR);
    if data.exists() || !former.is_dir() {
        return Ok(());
    }
    let failed = |e: std::io::Error| format!("reprise des données de {} : {e}", former.display());
    let partial = data.with_file_name(format!("{DATA_DIR}.reprise"));
    if partial.exists() {
        fs::remove_dir_all(&partial).map_err(failed)?;
    }
    copy_dir(&former, &partial).map_err(failed)?;
    fs::rename(&partial, data).map_err(failed)
}

fn ensure_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("création de {}: {e}", dir.display()))
}

fn entity_dir(app: &AppHandle, dir_name: &str) -> Result<PathBuf, String> {
    let dir = data_dir(app)?.join(dir_name);
    ensure_dir(&dir)?;
    Ok(dir)
}

fn entity_path<T: Entity>(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    Ok(entity_dir(app, T::DIR)?.join(format!("{id}.json")))
}

pub fn load<T: Entity>(app: &AppHandle, id: &str) -> Result<T, String> {
    let path = entity_path::<T>(app, id)?;
    let raw = fs::read_to_string(&path).map_err(|e| format!("{} introuvable : {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("{} illisible : {e}", path.display()))
}

/// Chaque fiche d'un dossier, ou pourquoi elle ne se lit pas : son fichier et la raison.
fn read_all<T: DeserializeOwned>(dir: &Path) -> Result<Vec<Result<T, (PathBuf, String)>>, String> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().and_then(|e| e.to_str()) == Some("json") {
            let read = fs::read_to_string(&path).map_err(|e| e.to_string());
            out.push(read.and_then(|raw| serde_json::from_str(&raw).map_err(|e| e.to_string())).map_err(|e| (path, e)));
        }
    }
    Ok(out)
}

/// Les fiches lisibles. Une fiche abîmée ne cache pas les autres : `unreadable` la signale.
pub fn list<T: Entity>(app: &AppHandle) -> Result<Vec<T>, String> {
    Ok(read_all(&entity_dir(app, T::DIR)?)?.into_iter().filter_map(Result::ok).collect())
}

/// Toutes les fiches, ou une erreur : pour ce qui déplacerait des données d'après la liste.
fn list_whole<T: Entity>(app: &AppHandle) -> Result<Vec<T>, String> {
    read_all(&entity_dir(app, T::DIR)?)?.into_iter().map(|r| r.map_err(|(path, e)| format!("{} illisible : {e}", path.display()))).collect()
}

/// Un fichier du dossier de données que le logiciel ne sait pas lire. Il y reste tel quel.
#[derive(Debug, Serialize)]
pub struct Unreadable {
    kind: EntityKind,
    path: PathBuf,
    reason: String,
}

pub fn unreadable(app: &AppHandle) -> Result<Vec<Unreadable>, String> {
    fn of<T: Entity>(app: &AppHandle, out: &mut Vec<Unreadable>) -> Result<(), String> {
        let broken = read_all::<T>(&entity_dir(app, T::DIR)?)?.into_iter().filter_map(Result::err);
        out.extend(broken.map(|(path, reason)| Unreadable { kind: T::KIND, path, reason }));
        Ok(())
    }
    let mut out = Vec::new();
    of::<Scene>(app, &mut out)?;
    of::<SpeakerModel>(app, &mut out)?;
    of::<CabinetModel>(app, &mut out)?;
    of::<BumperModel>(app, &mut out)?;
    of::<BumperBarModel>(app, &mut out)?;
    of::<TargetGroup>(app, &mut out)?;
    of::<Material>(app, &mut out)?;
    of::<Sound>(app, &mut out)?;
    Ok(out)
}

/// Écrit sans poser de question : sert aussi bien à l'enregistrement demandé
/// par l'utilisateur qu'à l'installation du catalogue de base, qui doit
/// pouvoir écraser un fichier existant.
fn write<T: Entity>(app: &AppHandle, entity: &T) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(entity).map_err(|e| e.to_string())?;
    // Une autre fenêtre peut lire la bibliothèque au même moment.
    speaker_files::write_bytes(&entity_path::<T>(app, entity.id())?, raw.as_bytes())
}

pub fn save<T: Entity>(app: &AppHandle, entity: &T) -> Result<(), String> {
    check_id(entity.id())?;
    refuse_if_builtin::<T>(entity.id())?;
    entity.check()?;
    write(app, entity)
}

pub fn delete<T: Entity>(app: &AppHandle, id: &str) -> Result<(), String> {
    refuse_if_builtin::<T>(id)?;
    remove::<T>(app, id)
}

/// Retire un élément du disque, sans se demander à qui il appartient : les
/// appelants ont déjà tranché.
fn remove<T: Entity>(app: &AppHandle, id: &str) -> Result<(), String> {
    let path = entity_path::<T>(app, id)?;
    if path.exists() {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("settings.json"))
}

pub fn load_settings(app: &AppHandle) -> Result<Settings, String> {
    let path = settings_path(app)?;
    if !path.exists() {
        return Ok(Settings::default());
    }
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&raw).map_err(|e| format!("réglages illisibles : {e}"))
}

pub fn save_settings(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    // Des réglages coupés en deux bloqueraient tous les calculs.
    speaker_files::write_bytes(&settings_path(app)?, raw.as_bytes())
}

/// Ce qu'une version du logiciel a installé dans le dossier de données. Écrit
/// à côté des catalogues, relu au lancement suivant : c'est lui qui permet de
/// distinguer « composant de base retiré par une mise à jour » de « créé par
/// l'utilisateur », donc de nettoyer sans jamais toucher aux fichiers de
/// l'utilisateur.
pub type BuiltinIds = BTreeMap<EntityKind, Vec<String>>;

fn contains(ids: &BuiltinIds, kind: EntityKind, id: &str) -> bool {
    ids.get(&kind).is_some_and(|known| known.iter().any(|k| k == id))
}

fn builtins_manifest_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("builtins.json"))
}

/// Une opération à mener sur chaque famille du catalogue livré. Le seul endroit
/// où ces familles sont énumérées ; les projets n'en sont pas, ils appartiennent
/// tous à l'utilisateur.
trait ForEachBuiltin {
    fn run<T: Entity>(&mut self, items: Vec<Builtin<T>>) -> Result<(), String>;

    fn run_all(&mut self) -> Result<(), String> {
        self.run(seed::builtin_targets())?;
        self.run(seed::builtin_materials())
    }
}

/// Identifiants livrés par la version en cours d'exécution.
pub fn builtin_ids() -> BuiltinIds {
    struct Collect(BuiltinIds);
    impl ForEachBuiltin for Collect {
        fn run<T: Entity>(&mut self, items: Vec<Builtin<T>>) -> Result<(), String> {
            self.0.insert(T::KIND, items.into_iter().map(|b| b.id).collect());
            Ok(())
        }
    }
    let mut out = Collect(BuiltinIds::new());
    out.run_all().expect("recenser le catalogue n'écrit rien");
    out.0
}

/// Un composant de base ne s'enregistre ni ne se supprime depuis
/// l'application : il appartient au logiciel, seule une mise à jour le fait
/// bouger. Refuser explicitement plutôt que d'écrire un fichier qui serait
/// écrasé au prochain lancement — un enregistrement silencieusement annulé
/// serait pire que pas d'enregistrement du tout (brief §11.6).
fn refuse_if_builtin<T: Entity>(id: &str) -> Result<(), String> {
    if contains(&builtin_ids(), T::KIND, id) {
        return Err(format!(
            "{} fait partie du catalogue livré avec le logiciel : il ne se modifie et ne se supprime pas ici. Pars d'une copie pour le changer.",
            T::THIS
        ));
    }
    Ok(())
}

/// Ce qu'une version précédente avait installé dans une famille et que celle-ci
/// ne livre plus.
///
/// C'est la seule liste que la synchronisation a le droit de supprimer. Elle se
/// calcule par différence contre le manifeste, jamais contre le contenu du
/// dossier : un élément absent du manifeste a été créé par l'utilisateur, et il
/// n'appartient pas au logiciel de l'effacer.
fn stale(previous: &BuiltinIds, current: &BuiltinIds, kind: EntityKind) -> Vec<String> {
    let known = previous.get(&kind).into_iter().flatten();
    known.filter(|id| !contains(current, kind, id)).cloned().collect()
}

/// Installe le catalogue de base et le tient à jour.
///
/// Appelée à **chaque** lancement, pas seulement sur une installation vierge :
/// c'est ce qui fait qu'une mise à jour du logiciel propage ses corrections
/// dans un dossier de données existant, sans qu'il faille l'effacer. Les
/// éléments livrés sont réécrits tels quels ; ceux qu'une version précédente
/// avait installés et qui ne sont plus livrés sont retirés — et uniquement
/// ceux-là, d'où le manifeste. Tout ce que l'utilisateur a créé est laissé
/// intact. Une famille qui n'est plus livrée du tout n'est pas parcourue : ses
/// fiches restent, et appartiennent à l'utilisateur.
pub fn sync_builtins(app: &AppHandle) -> Result<(), String> {
    let previous: BuiltinIds = match fs::read_to_string(builtins_manifest_path(app)?) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        // Première installation, ou manifeste illisible : on réinstalle tout et
        // on ne supprime rien. Ne jamais deviner une suppression.
        Err(_) => BuiltinIds::default(),
    };
    let current = builtin_ids();

    struct Sync<'a> {
        app: &'a AppHandle,
        previous: &'a BuiltinIds,
        current: &'a BuiltinIds,
    }
    impl ForEachBuiltin for Sync<'_> {
        fn run<T: Entity>(&mut self, items: Vec<Builtin<T>>) -> Result<(), String> {
            for builtin in &items {
                write(self.app, &builtin.model)?;
            }
            for id in stale(self.previous, self.current, T::KIND) {
                remove::<T>(self.app, &id)?;
            }
            Ok(())
        }
    }
    Sync { app, previous: &previous, current: &current }.run_all()?;

    // La SA303 était livrée avec le logiciel. Elle reste là, et devient une graine téléchargée :
    // elle se modifie, se supprime, et ses mises à jour sont signalées.
    if contains(&previous, EntityKind::Speakers, online::FORMERLY_SHIPPED) {
        online::adopt_shipped(app, &previous)?;
    }

    let raw = serde_json::to_string_pretty(&current).map_err(|e| e.to_string())?;
    speaker_files::write_bytes(&builtins_manifest_path(app)?, raw.as_bytes())
}

/// Où vont les fichiers des grappes une fois reprises : rien n'est effacé.
const FORMER_CLUSTERS: &str = "clusters-avant-projets";

/// Chaque projet reçoit une copie des grappes qu'il cite. Rend celles que
/// l'utilisateur avait créées et qu'aucun projet ne pose.
fn adopt(scenes: &mut [Scene], clusters: &[Cluster], shipped: &BuiltinIds) -> Vec<Cluster> {
    let mut placed = std::collections::BTreeSet::new();
    for scene in scenes {
        for array in &scene.arrays {
            let id = &array.cluster_id;
            placed.insert(id.clone());
            if scene.clusters.iter().all(|c| &c.id != id) {
                scene.clusters.extend(clusters.iter().find(|c| &c.id == id).cloned());
            }
        }
    }
    let lost = |c: &&Cluster| !placed.contains(&c.id) && !contains(shipped, EntityKind::Clusters, &c.id);
    clusters.iter().filter(lost).cloned().collect()
}

/// Les grappes étaient partagées par tous les projets ; chacun a maintenant les
/// siennes. Une seule fois : le dossier d'origine est renommé à la fin.
fn give_clusters_to_projects(app: &AppHandle) -> Result<(), String> {
    let data = data_dir(app)?;
    let from = data.join("clusters");
    if !from.is_dir() {
        return Ok(());
    }
    let shipped = fs::read_to_string(builtins_manifest_path(app)?).ok();
    let shipped: BuiltinIds = shipped.and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default();
    let mut clusters = Vec::new();
    for entry in fs::read_dir(&from).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|e| e == "json") {
            let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            clusters.push(serde_json::from_str::<Cluster>(&raw).map_err(|e| format!("{} : {e}", path.display()))?);
        }
    }
    let mut scenes = list_whole::<Scene>(app)?;
    let lost = adopt(&mut scenes, &clusters, &shipped);
    scenes.iter().try_for_each(|s| write(app, s))?;
    if !lost.is_empty() {
        // Identifiant fixe : reprendre après une interruption n'en fait pas deux.
        let empty = serde_json::json!({
            "id": "mes-grappes", "name": "Mes grappes", "arrays": [], "surfaces": [],
            "atmosphere": {"temperatureC": 20.0, "humidityPct": 50.0, "pressureKpa": 101.325},
        });
        let mut scene: Scene = serde_json::from_value(empty).map_err(|e| e.to_string())?;
        scene.clusters = lost;
        write(app, &scene)?;
    }
    fs::rename(&from, data.join(FORMER_CLUSTERS)).map_err(|e| e.to_string())
}

/// Où vont les fiches des projets sans fichier, une fois le fichier écrit : rien n'est effacé.
const FORMER_DRAFTS: &str = "projets-sans-fichier";

/// Les projets que l'application gardait faute de fichier, et leur fiche. `unreadable` signale ceux
/// qui ne se lisent pas ; ils restent où ils sont.
pub fn drafts(app: &AppHandle) -> Result<Vec<(PathBuf, Scene)>, String> {
    let found = list::<Scene>(app)?;
    found.into_iter().map(|s| Ok((entity_path::<Scene>(app, &s.id)?, s))).collect()
}

/// Ce projet a maintenant son fichier.
pub fn retire_draft(app: &AppHandle, sheet: &Path) -> Result<(), String> {
    let dir = data_dir(app)?.join(FORMER_DRAFTS);
    ensure_dir(&dir)?;
    fs::rename(sheet, dir.join(sheet.file_name().expect("une fiche a un nom"))).map_err(|e| format!("{} : {e}", sheet.display()))
}

/// Peuple le répertoire de données au premier lancement, puis installe et met à
/// jour le catalogue de base.
pub fn ensure_seeded(app: &AppHandle) -> Result<(), String> {
    // En premier, et bloquant : démarrer à vide ferait croire les projets perdus, et
    // la reprise ne serait plus jamais tentée.
    take_over_former_data(&data_path(app)?)?;
    // Les réglages ne font pas partie du catalogue : l'utilisateur les ajuste,
    // donc on ne les écrase jamais — on les crée seulement s'ils manquent.
    if !settings_path(app)?.exists() {
        save_settings(app, &Settings::default())?;
    }
    // Avant tout le reste : des projets citent encore ces grappes.
    if let Err(e) = give_clusters_to_projects(app) {
        eprintln!("grappes de la bibliothèque : {e}");
    }
    sync_builtins(app)?;
    // Un dossier abîmé ne doit pas empêcher le logiciel de démarrer : l'éditeur
    // et la prédiction diront lequel.
    if let Err(e) = speaker_files::complete_library(app) {
        eprintln!("dossiers d'enceinte : {e}");
    }
    if let Err(e) = online::clean_downloads(app) {
        eprintln!("graines téléchargées : {e}");
    }
    if let Err(e) = crate::equipment::clean(app) {
        eprintln!("matériel des projets : {e}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn former_data_is_copied_once_and_left_untouched() {
        let root = std::env::temp_dir().join(format!("grappe-reprise-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let former = root.join(FORMER_DATA_DIR);
        let data = root.join(DATA_DIR);
        fs::create_dir_all(former.join("scenes")).unwrap();
        fs::write(former.join("scenes/a.json"), "projet").unwrap();
        // Reste d'une reprise interrompue.
        fs::create_dir_all(root.join("Grappe.reprise")).unwrap();
        fs::write(root.join("Grappe.reprise/moitié"), "x").unwrap();

        take_over_former_data(&data).unwrap();
        assert_eq!(fs::read_to_string(data.join("scenes/a.json")).unwrap(), "projet");
        assert!(!data.join("moitié").exists());
        assert!(!root.join("Grappe.reprise").exists());

        // Ensuite les deux dossiers vivent leur vie.
        fs::write(data.join("scenes/a.json"), "modifié").unwrap();
        take_over_former_data(&data).unwrap();
        assert_eq!(fs::read_to_string(data.join("scenes/a.json")).unwrap(), "modifié");
        assert_eq!(fs::read_to_string(former.join("scenes/a.json")).unwrap(), "projet");
        fs::remove_dir_all(&root).unwrap();
    }

    /// Une fiche abîmée ne cache pas ses voisines, et se dit.
    #[test]
    fn a_broken_file_does_not_hide_the_others() {
        let dir = std::env::temp_dir().join(format!("grappe-abimee-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let good = seed::sa303::bumpers().remove(0);
        fs::write(dir.join("bonne.json"), serde_json::to_string(&good).unwrap()).unwrap();
        fs::write(dir.join("coupée.json"), "{\"id\": \"cou").unwrap();
        fs::write(dir.join("notes.txt"), "rien").unwrap();
        let (read, broken): (Vec<_>, Vec<_>) = read_all::<BumperModel>(&dir).unwrap().into_iter().partition(Result::is_ok);
        assert_eq!(read.into_iter().map(Result::unwrap).collect::<Vec<_>>(), [good]);
        let broken: Vec<_> = broken.into_iter().map(|b| b.unwrap_err().0).collect();
        assert_eq!(broken, [dir.join("coupée.json")]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_first_install_has_nothing_to_take_over() {
        let root = std::env::temp_dir().join(format!("grappe-neuf-{}", std::process::id()));
        take_over_former_data(&root.join(DATA_DIR)).unwrap();
        assert!(!root.exists());
    }

    /// Le perçage de couronne est déclaré par l'enceinte, plus déduit d'une
    /// parité. Ce qu'il faut vérifier n'est donc plus « chaque trou est-il du
    /// bon côté de la parité », mais « la fiche déclare-t-elle bien le
    /// perçage relevé » : c'est elle qui fait foi au calcul.
    #[test]
    fn every_sa303_declares_the_arc_each_hole_is_drilled_on() {
        use grappe_rigging::speaker::CrownRow;

        for model in &seed::sa303::speakers() {
            let id = &model.id;
            let crown = &model.mechanical.crown;

            for &s in &seed::SA303_SHORT_ARC_SPLAYS {
                assert_eq!(crown.row_at(s), CrownRow::Int, "{id} : {s}° hors arc court");
            }
            for &s in &seed::SA303_LONG_ARC_SPLAYS {
                assert_eq!(crown.row_at(s), CrownRow::Ext, "{id} : {s}° hors arc long");
            }
            // Et la déclaration ne contient rien d'autre que l'arc court : un
            // splay en trop y serait silencieusement mis sur le petit rayon.
            assert_eq!(
                crown.inner_splays.len(),
                seed::SA303_SHORT_ARC_SPLAYS.len(),
                "{id} : arc court déclaré différent du perçage relevé"
            );
            // Les deux arcs réunis sont exactement la grille de splay percée :
            // un trou absent des deux n'aurait aucune rangée déclarée.
            let mut declared = model.mechanical.splay_grid.clone();
            declared.sort_by(f64::total_cmp);
            assert_eq!(declared, seed::sa303_splay_grid(), "{id} : grille");
        }
    }

    /// Le projet de dimensionnement est un fichier du dépôt : personne ne le
    /// relit avant de l'ouvrir. Chaque grappe doit passer le solveur.
    #[test]
    fn every_cluster_of_the_sizing_project_is_buildable() {
        let clusters = seed::sizing_clusters();
        assert!(!clusters.is_empty());
        let (bumpers, bars) = (seed::sa303::bumpers(), seed::sa303::bars());
        let speakers = grappe_core::speaker::rigging(&seed::sa303::speakers());
        let settings = Settings::default();
        let mut ids = std::collections::HashSet::new();
        for c in &clusters {
            assert!(ids.insert(&c.id), "deux grappes partagent l'identifiant {}", c.id);
            let bumper = bumpers.iter().find(|b| b.id == c.bumper_model_id).expect("bumper de la SA303");
            grappe_rigging::compute_cluster(&speakers, c, &settings, bumper, &bars)
                .unwrap_or_else(|e| panic!("« {} » : {}", c.name, e.reason));
        }
    }

    #[test]
    fn projects_take_their_clusters_and_no_user_cluster_is_lost() {
        let raw = include_str!("../../crates/grappe-core/tests/data/grappe-droite-12u.json");
        let cluster = |id: &str| Cluster { id: id.into(), ..serde_json::from_str(raw).unwrap() };
        let scene = |used: &[&str]| -> Scene {
            let array = |id: &&str| serde_json::json!({"id": id, "name": id, "clusterId": id, "x": 0.0, "y": 0.0,
                "bumperHeight": null, "azimuthDeg": 0.0, "gainDb": 0.0, "enabled": true});
            serde_json::from_value(serde_json::json!({
                "id": "s", "name": "s", "surfaces": [], "arrays": used.iter().map(array).collect::<Vec<_>>(),
                "atmosphere": {"temperatureC": 20.0, "humidityPct": 50.0, "pressureKpa": 101.325},
            })).unwrap()
        };
        let all = ["demo-a", "demo-b", "posee", "oubliee"].map(cluster);
        let mut scenes = [scene(&["demo-a", "posee", "posee"]), scene(&["posee", "disparue"])];
        let lost = adopt(&mut scenes, &all, &ids(&[], &["demo-a", "demo-b"]));
        let held = |s: &Scene| s.clusters.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
        assert_eq!(held(&scenes[0]), ["demo-a", "posee"]);
        assert_eq!(held(&scenes[1]), ["posee"]);
        assert_eq!(lost, [cluster("oubliee")]);
        // Recommencer ne change rien.
        let once = scenes.clone();
        adopt(&mut scenes, &all, &BuiltinIds::new());
        assert_eq!(scenes, once);
    }

    fn ids(speakers: &[&str], clusters: &[&str]) -> BuiltinIds {
        let own = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect();
        BTreeMap::from([(EntityKind::Speakers, own(speakers)), (EntityKind::Clusters, own(clusters))])
    }

    #[test]
    fn an_update_that_drops_a_component_removes_it_and_nothing_else() {
        // Version précédente : deux enceintes et deux grappes livrées.
        let previous = ids(&["sa303-isophase", "sa303-retire"], &["demo-a", "demo-b"]);
        // Cette version ne livre plus « sa303-retire » ni « demo-b ». Ce que
        // l'utilisateur a créé n'est dans aucune des deux listes : il ne peut
        // pas en sortir.
        let current = ids(&["sa303-isophase"], &["demo-a"]);
        assert_eq!(stale(&previous, &current, EntityKind::Speakers), ["sa303-retire"]);
        assert_eq!(stale(&previous, &current, EntityKind::Clusters), ["demo-b"]);
        assert!(stale(&previous, &current, EntityKind::Bumpers).is_empty());
    }

    #[test]
    fn a_first_install_or_a_relaunch_removes_nothing() {
        let current = builtin_ids();
        for &kind in current.keys() {
            assert!(stale(&BuiltinIds::new(), &current, kind).is_empty());
            assert!(stale(&current, &current, kind).is_empty());
        }
    }

    #[test]
    fn a_manifest_written_by_an_older_version_is_still_read() {
        // Illisible, il serait pris pour une première installation, et ce qui
        // n'est plus livré resterait pour toujours dans le dossier.
        let old = r#"{"speakers":["a"],"bumpers":[],"bumperBars":["b"],"clusters":[],"targets":[]}"#;
        let ids: BuiltinIds = serde_json::from_str(old).unwrap();
        assert!(contains(&ids, EntityKind::Speakers, "a") && contains(&ids, EntityKind::BumperBars, "b"));
    }

    #[test]
    fn a_shipped_component_cannot_be_saved_or_deleted_from_the_app() {
        // Sans ce refus, l'enregistrement réussirait puis serait écrasé au
        // lancement suivant : une modification perdue en silence, exactement ce
        // que le brief interdit (§11.6).
        let shipped = builtin_ids();
        let target = shipped[&EntityKind::Targets].first().expect("une target livrée");
        let err = refuse_if_builtin::<TargetGroup>(target)
            .expect_err("un composant livré doit être refusé");
        assert!(err.contains("catalogue"), "message obtenu : {err}");

        // Un identifiant inconnu du catalogue reste libre, comme la SA303 qui n'y est plus.
        refuse_if_builtin::<TargetGroup>("une-target-a-moi").expect("id utilisateur");
        refuse_if_builtin::<SpeakerModel>("sa303-isophase").expect("plus livrée");
    }

    #[test]
    fn shipped_targets_tilt_more_as_they_get_louder() {
        // Plus on joue fort, plus l'écart entre subs et aigus se creuse.
        for b in seed::builtin_targets() {
            let mut curves = b.model.curves;
            curves.sort_by(|a, b| a.level_dba.total_cmp(&b.level_dba));
            let gain = |c: &grappe_acoustics::target::TargetCurve, f: f64| {
                c.points.iter().find(|p| p.frequency_hz == f).unwrap().gain_db
            };
            for w in curves.windows(2) {
                assert!(gain(&w[0], 63.0) <= gain(&w[1], 63.0), "{} : subs", b.id);
                assert!(gain(&w[0], 8000.0) > gain(&w[1], 8000.0), "{} : aigus", b.id);
            }
        }
    }

    #[test]
    fn every_asset_is_named_after_the_id_it_declares() {
        // Le fichier écrit dans le dossier de données est nommé d'après le nom
        // de l'asset, alors que l'index et les références de grappe utilisent le
        // champ `id` du JSON. S'ils divergeaient, l'élément serait introuvable
        // par son propre identifiant.
        struct Check;
        impl ForEachBuiltin for Check {
            fn run<T: Entity>(&mut self, items: Vec<Builtin<T>>) -> Result<(), String> {
                for b in &items {
                    assert_eq!(b.id, b.model.id(), "{}/{}.json", T::DIR, b.id);
                    b.model.check()?;
                }
                Ok(())
            }
        }
        Check.run_all().unwrap();
    }
}
