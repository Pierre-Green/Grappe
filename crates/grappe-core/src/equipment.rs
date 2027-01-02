//! Le matériel d'un projet : une copie de chaque pièce qu'il utilise.
//!
//! Un projet se calcule avec ses propres pièces, jamais avec celles de la
//! bibliothèque de qui l'ouvre : il donne le même résultat partout, et une mise à
//! jour du logiciel ne change pas une charge déjà calculée.
//!
//! Les fiches sont ici en entier. Les fichiers lourds (relevés, modèles 3D) sont
//! désignés par leur empreinte SHA-256 ; `project` dit où ils se rangent.

use crate::scene::Scene;
use grappe_acoustics::{Material, TargetGroup};
use grappe_rigging::attachment::AdapterModel;
use grappe_rigging::bumper::{BumperBarModel, BumperModel};
use crate::cabinet::CabinetModel;
use grappe_rigging::cluster::Cluster;
use grappe_loudspeaker::{check_id, SpeakerData};
use crate::speaker::SpeakerModel;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// Nom d'un fichier embarqué : il ne dépend que de son contenu.
pub fn fingerprint(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn is_fingerprint(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Equipment {
    pub speakers: Vec<SpeakerModel>,
    pub bumpers: Vec<BumperModel>,
    pub bumper_bars: Vec<BumperBarModel>,
    pub adapters: Vec<AdapterModel>,
    pub cabinets: Vec<CabinetModel>,
    pub targets: Vec<TargetGroup>,
    pub materials: Vec<Material>,
    /// Mesures et modèles 3D des enceintes qui en ont.
    pub folders: Vec<Folder>,
}

/// Le dossier d'une enceinte, tel que le projet l'emporte.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub data: SpeakerData,
    /// Empreinte de chaque relevé réduit, par identifiant de relevé.
    pub sets: BTreeMap<String, String>,
    #[serde(default)]
    pub mesh: Option<EmbeddedMesh>,
    /// Empreinte du `.grain` à ballons, embarqué entier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balloons: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddedMesh {
    /// Empreinte du modèle d'origine, qui n'est pas embarqué : elle dit si celui
    /// de la bibliothèque a changé.
    pub source: String,
    /// Empreinte du GLB allégé, déjà posé : en mètres dans le repère de
    /// l'enceinte. `None` tant qu'il n'est pas fait.
    #[serde(default)]
    pub light: Option<String>,
}

/// Ce qu'une scène cite.
#[derive(Clone, Debug, Default)]
pub struct Needs {
    /// Enceintes, en grappe ou posées seules.
    models: BTreeSet<String>,
    bumpers: BTreeSet<String>,
    target: Option<String>,
    materials: BTreeSet<String>,
}

impl Needs {
    pub fn of_clusters<'a>(clusters: impl IntoIterator<Item = &'a Cluster>) -> Self {
        let mut needs = Self::default();
        for c in clusters {
            needs.models.extend(c.speaker_model_ids.iter().cloned());
            needs.bumpers.insert(c.bumper_model_id.clone());
        }
        needs
    }

    pub fn of(scene: &Scene) -> Self {
        let mut needs = Self::of_clusters(&scene.clusters);
        needs.models.extend(scene.cabinets.iter().map(|c| c.model_id.clone()));
        needs.target = scene.target.as_ref().map(|t| t.group_id.clone());
        needs.materials.extend(scene.ground_material_id.clone());
        needs.materials.extend(scene.scenery.iter().filter_map(|m| m.material_id.clone()));
        needs
    }
}

/// Une pièce rangée par identifiant.
pub trait Part: Clone + PartialEq {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
}
macro_rules! part {
    ($($model:ty),+) => {$(
        impl Part for $model {
            fn id(&self) -> &str { &self.id }
            fn name(&self) -> &str { &self.name }
        }
    )+};
}
part!(SpeakerModel, BumperModel, BumperBarModel, AdapterModel, CabinetModel, TargetGroup, Material);

fn find<'a, T: Part>(parts: &'a [T], id: &str) -> Option<&'a T> {
    parts.iter().find(|p| p.id() == id)
}

/// Copie depuis `from` les pièces demandées qui manquent. Rend celles ajoutées.
fn take<'a, T: Part>(mine: &mut Vec<T>, from: &[T], ids: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let mut added = Vec::new();
    for id in ids {
        if find(mine, id).is_none() {
            if let Some(part) = find(from, id) {
                mine.push(part.clone());
                added.push(id.clone());
            }
        }
    }
    added
}

/// Une pièce dont la bibliothèque a une autre version que le projet.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Difference {
    pub id: String,
    pub name: String,
    /// Ce qui diffère : « fiche », « mesures », « ballons », « modèle 3D », « barre de déport ».
    pub parts: Vec<&'static str>,
    /// Les charges des grappes peuvent changer.
    pub affects_loads: bool,
}

impl Equipment {
    pub fn folder(&self, id: &str) -> Option<&Folder> {
        self.folders.iter().find(|f| f.data.speaker_id == id)
    }

    fn set_folder(&mut self, id: &str, folder: Option<Folder>) {
        self.folders.retain(|f| f.data.speaker_id != id);
        self.folders.extend(folder);
    }

    /// Prend dans `from` ce qui manque à `needs`. Une pièce déjà là n'est jamais
    /// remplacée. `folder` donne les mesures et le modèle 3D d'une enceinte ajoutée.
    pub fn complete(
        &mut self,
        needs: &Needs,
        from: &Equipment,
        folder: impl Fn(&str) -> Result<Option<Folder>, String>,
    ) -> Result<(), String> {
        let mut added = take(&mut self.speakers, &from.speakers, &needs.models);
        added.extend(take(&mut self.cabinets, &from.cabinets, &needs.models));
        for id in added {
            let found = folder(&id)?;
            self.set_folder(&id, found);
        }
        for id in take(&mut self.bumpers, &from.bumpers, &needs.bumpers) {
            // Un bumper vient avec sa barre. Une barre ajoutée plus tard à la
            // bibliothèque ne change donc pas l'accroche d'un projet existant.
            take(&mut self.bumper_bars, &from.bumper_bars, bar_of(&self.bumpers, &id, &from.bumper_bars).as_ref());
        }
        take(&mut self.targets, &from.targets, &needs.target);
        take(&mut self.materials, &from.materials, &needs.materials);
        Ok(())
    }

    /// Retire ce que plus rien n'utilise, sauf ce que la bibliothèque n'a pas : une
    /// pièce reçue avec le projet serait perdue.
    pub fn prune(&mut self, needs: &Needs, library: &Equipment) {
        fn keep<T: Part>(parts: &mut Vec<T>, library: &[T], used: impl Fn(&str) -> bool) {
            parts.retain(|p| used(p.id()) || find(library, p.id()).is_none());
        }
        keep(&mut self.speakers, &library.speakers, |id| needs.models.contains(id));
        keep(&mut self.cabinets, &library.cabinets, |id| needs.models.contains(id));
        keep(&mut self.bumpers, &library.bumpers, |id| needs.bumpers.contains(id));
        keep(&mut self.targets, &library.targets, |id| needs.target.as_deref() == Some(id));
        keep(&mut self.materials, &library.materials, |id| needs.materials.contains(id));
        let bars: BTreeSet<String> = self.bumpers.iter().filter_map(|b| Some(b.bar(&self.bumper_bars)?.id.clone())).collect();
        keep(&mut self.bumper_bars, &library.bumper_bars, |id| bars.contains(id));
        let Self { speakers, cabinets, folders, .. } = self;
        folders.retain(|f| {
            let id = &f.data.speaker_id;
            find(speakers, id).is_some() || find(cabinets, id).is_some()
        });
    }

    /// Les pièces du projet que la bibliothèque a dans une autre version. Celles
    /// qu'elle n'a pas ne sont pas signalées : il n'y a rien à proposer. La marque ne
    /// fait que ranger la bibliothèque : seule, elle n'est pas une différence.
    pub fn differences(
        &self,
        library: &Equipment,
        folder: impl Fn(&str) -> Result<Option<Folder>, String>,
    ) -> Result<Vec<Difference>, String> {
        let mut out = Vec::new();
        let mut note = |id: &str, name: &str, parts: Vec<&'static str>, affects_loads: bool| {
            if !parts.is_empty() {
                out.push(Difference { id: id.into(), name: name.into(), parts, affects_loads });
            }
        };
        let contents = |id: &str| -> Result<Vec<&'static str>, String> {
            let theirs = folder(id)?;
            Ok(folder_differences(self.folder(id), theirs.as_ref()))
        };
        for mine in &self.speakers {
            let Some(theirs) = find(&library.speakers, &mine.id) else { continue };
            let sheet = *mine != SpeakerModel { brand: mine.brand.clone(), ..theirs.clone() };
            let mut parts = if sheet { vec!["fiche"] } else { vec![] };
            parts.extend(contents(&mine.id)?);
            note(&mine.id, &theirs.name, parts, sheet);
        }
        for mine in &self.cabinets {
            let Some(theirs) = find(&library.cabinets, &mine.id) else { continue };
            let mut parts = if *mine != (CabinetModel { brand: mine.brand.clone(), ..theirs.clone() }) { vec!["fiche"] } else { vec![] };
            parts.extend(contents(&mine.id)?);
            note(&mine.id, &theirs.name, parts, false);
        }
        for mine in &self.bumpers {
            let Some(theirs) = find(&library.bumpers, &mine.id) else { continue };
            let mut parts = if *mine != (BumperModel { brand: mine.brand.clone(), ..theirs.clone() }) { vec!["fiche"] } else { vec![] };
            let bar = |b: Option<&BumperBarModel>| b.map(|b| BumperBarModel { brand: String::new(), ..b.clone() });
            if bar(mine.bar(&self.bumper_bars)) != bar(theirs.bar(&library.bumper_bars)) {
                parts.push("barre de déport");
            }
            note(&mine.id, &theirs.name, parts, true);
        }
        for mine in &self.targets {
            let Some(theirs) = find(&library.targets, &mine.id) else { continue };
            note(&mine.id, &theirs.name, if mine != theirs { vec!["courbes"] } else { vec![] }, false);
        }
        for mine in &self.materials {
            let Some(theirs) = find(&library.materials, &mine.id) else { continue };
            note(&mine.id, &theirs.name, if mine != theirs { vec!["fiche"] } else { vec![] }, false);
        }
        Ok(out)
    }

    /// Prend la version de la bibliothèque pour ces pièces-là.
    pub fn update(
        &mut self,
        ids: &[String],
        library: &Equipment,
        folder: impl Fn(&str) -> Result<Option<Folder>, String>,
    ) -> Result<(), String> {
        fn replace<T: Part>(parts: &mut [T], library: &[T], id: &str) -> bool {
            let found = parts.iter_mut().find(|p| p.id() == id).zip(find(library, id));
            found.map(|(mine, theirs)| *mine = theirs.clone()).is_some()
        }
        for id in ids {
            let speaker = replace(&mut self.speakers, &library.speakers, id);
            let cabinet = replace(&mut self.cabinets, &library.cabinets, id);
            if speaker || cabinet {
                let mut new = folder(id)?;
                // Le même modèle 3D, posé pareil : l'allégé reste bon.
                let before = self.folder(id).filter(|f| new.as_ref().is_some_and(|n| same_mesh(f, n)));
                if let (Some(Folder { mesh: Some(new), .. }), Some(Folder { mesh: Some(old), .. })) = (&mut new, before) {
                    new.light.clone_from(&old.light);
                }
                self.set_folder(id, new);
            }
            if replace(&mut self.bumpers, &library.bumpers, id) {
                // Une même barre peut servir à deux bumpers du projet : ils la partagent.
                if let Some(bar) = bar_of(&library.bumpers, id, &library.bumper_bars) {
                    self.bumper_bars.retain(|b| b.id != bar);
                    take(&mut self.bumper_bars, &library.bumper_bars, [&bar]);
                }
            }
            replace(&mut self.targets, &library.targets, id);
            replace(&mut self.materials, &library.materials, id);
        }
        Ok(())
    }

    /// Empreintes des fichiers que le projet emporte avec ce matériel.
    pub fn files(&self) -> BTreeSet<&str> {
        self.folders
            .iter()
            .flat_map(|f| f.sets.values().chain(f.mesh.iter().filter_map(|m| m.light.as_ref())).chain(&f.balloons))
            .map(String::as_str)
            .collect()
    }

    /// Ce matériel peut venir d'un fichier reçu.
    pub fn check(&self) -> Result<(), String> {
        fn unique<T: Part>(parts: &[T]) -> Result<(), String> {
            let mut seen = BTreeSet::new();
            for p in parts {
                check_id(p.id())?;
                if !seen.insert(p.id()) {
                    return Err(format!("« {} » est en double", p.name()));
                }
            }
            Ok(())
        }
        unique(&self.speakers)?;
        unique(&self.bumpers)?;
        unique(&self.bumper_bars)?;
        unique(&self.adapters)?;
        unique(&self.cabinets)?;
        unique(&self.targets)?;
        unique(&self.materials)?;
        self.cabinets.iter().try_for_each(CabinetModel::check)?;
        self.targets.iter().try_for_each(TargetGroup::check)?;
        self.materials.iter().try_for_each(Material::check)?;
        self.folders.iter().try_for_each(|f| f.data.check())?;
        let sources = self.folders.iter().filter_map(|f| f.mesh.as_ref()).map(|m| m.source.as_str());
        match self.files().into_iter().chain(sources).find(|f| !is_fingerprint(f)) {
            Some(wrong) => Err(format!("empreinte invalide : « {wrong} »")),
            None => Ok(()),
        }
    }
}

fn bar_of(bumpers: &[BumperModel], id: &str, bars: &[BumperBarModel]) -> Option<String> {
    find(bumpers, id)?.bar(bars).map(|b| b.id.clone())
}

/// Le nom du fichier ne compte pas : il change d'un ordinateur à l'autre.
fn same_mesh(a: &Folder, b: &Folder) -> bool {
    let key = |f: &Folder| {
        let pose = f.data.mesh.as_ref().map(|m| (m.unit_mm, m.rotation_deg, m.offset_mm));
        (pose, f.mesh.as_ref().map(|m| m.source.clone()))
    };
    key(a) == key(b)
}

pub(crate) fn folder_differences(mine: Option<&Folder>, theirs: Option<&Folder>) -> Vec<&'static str> {
    let measured = |f: Option<&Folder>| {
        // Sans relevé, les origines ne servent à rien.
        f.filter(|f| !f.data.measurements.is_empty())
            .map(|f| (f.data.origins.clone(), f.data.measurements.clone(), f.sets.clone()))
    };
    let shaped = |f: Option<&Folder>| f.is_some_and(|f| f.mesh.is_some());
    let mesh = match (mine, theirs) {
        (Some(a), Some(b)) => !same_mesh(a, b),
        _ => shaped(mine) != shaped(theirs),
    };
    let mut out = Vec::new();
    if measured(mine) != measured(theirs) {
        out.push("mesures");
    }
    // Le nom du fichier change d'un ordinateur à l'autre, pas son contenu. Un ballon fabriqué
    // suit la fiche et les relevés : seuls eux peuvent différer.
    let balloons = |f: Option<&Folder>| {
        let f = f?;
        let imported = f.data.balloons.as_ref().filter(|b| b.made_from.is_none())?;
        Some((f.balloons.clone()?, imported.variant.clone()))
    };
    if balloons(mine) != balloons(theirs) {
        out.push("ballons");
    }
    if mesh {
        out.push("modèle 3D");
    }
    out
}
