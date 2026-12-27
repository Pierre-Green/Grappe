//! Importer un GLL d'EASE : en faire des enceintes, ou donner un de ses ballons à une fiche.

use super::editor;
use super::library::announce;
use super::online::{self, Origin};
use super::project::name_of;
use crate::persistence::{self, Entity, EntityKind};
use crate::speaker_files as files;
use grappe_acoustics::gll::{BoxType, Converted, Frame, Gll};
use grappe_acoustics::sheet::CabinetKind;
use grappe_core::blank::{self, FrameSheet, NewSpeaker, SharedJoint, SpeakerKind};
use grappe_core::cabinet::CabinetModel;
use grappe_core::project::MAX_FILE_BYTES;
use grappe_core::speaker::SpeakerModel;
use grappe_core::view::Subject;
use grappe_rigging::bumper::BumperModel;
use grappe_rigging::speaker::{check_joint, BelowCompatibility, SplayRange};
use grappe_loudspeaker::{check_id, BalloonFile, Mesh, SpeakerData};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

pub const EXTENSIONS: &[&str] = &["gll", "GLL"];

/// Le fichier choisi, en attendant qu'on dise quoi en prendre. Un seul à la fois, repéré par
/// un numéro : deux fenêtres ne se mélangent pas.
#[derive(Default)]
pub struct OpenGll(Mutex<(u32, Option<Arc<Opened>>)>);

pub struct Opened {
    file: String,
    gll: Gll,
    /// Pris dans les GLL en ligne.
    origin: Option<Origin>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GllContent {
    ticket: u32,
    file: String,
    company: String,
    boxes: Vec<GllBox>,
    frames: Vec<GllFrame>,
    /// Les pièces déjà prises dans ce GLL en ligne, à mettre à jour.
    imported: Vec<String>,
}

/// Un cadre d'accroche, dont on peut faire un bumper.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GllFrame {
    name: String,
    mass_kg: Option<f64>,
    /// Trous de levage donnés par le fichier. 0 : ils seront proposés.
    pickups: usize,
    /// Les boîtes de grappe qui s'y suspendent.
    boxes: Vec<usize>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GllBox {
    name: String,
    detail: String,
    /// Largeur, hauteur, profondeur.
    size_mm: Option<[f64; 3]>,
    mass_kg: Option<f64>,
    sources: usize,
    /// Pourquoi elle ne s'importe pas.
    refusal: Option<&'static str>,
}

impl OpenGll {
    fn keep(&self, opened: Opened) -> Result<u32, String> {
        let mut kept = self.0.lock().map_err(|e| e.to_string())?;
        *kept = (kept.0.wrapping_add(1), Some(Arc::new(opened)));
        Ok(kept.0)
    }

    fn get(&self, ticket: u32) -> Result<Arc<Opened>, String> {
        let kept = self.0.lock().map_err(|e| e.to_string())?;
        kept.1.clone().filter(|_| kept.0 == ticket).ok_or_else(|| "ce GLL n'est plus ouvert : choisis-le à nouveau".into())
    }
}

impl Opened {
    fn at(&self, index: usize) -> Result<&BoxType, String> {
        self.gll.boxes.get(index).ok_or_else(|| "cette caisse n'est pas dans le GLL".into())
    }

    fn frame_at(&self, index: usize) -> Result<&Frame, String> {
        self.gll.frames.get(index).ok_or_else(|| "ce cadre n'est pas dans le GLL".into())
    }

    /// Plusieurs caisses d'un fichier portent parfois le même nom.
    fn name(&self, one: &BoxType) -> String {
        let shared = self.gll.boxes.iter().filter(|b| b.name == one.name).count() > 1;
        if shared && one.detail != one.name { format!("{} ({})", one.name, one.detail) } else { one.name.clone() }
    }

    /// Ses angles, si c'est une boîte de grappe : elle s'accroche à une autre, et n'est pas un sub.
    fn splays(&self, one: &BoxType, is_sub: bool) -> Option<Vec<f64>> {
        let splays = self.gll.splays(one);
        // Des côtés droits et de grands angles : une enceinte ordinaire, montée par paire.
        let pairs = one.taper_deg() < 0.5 && splays.last().is_some_and(|s| *s > 10.0);
        (!is_sub && !pairs && !splays.is_empty()).then_some(splays)
    }

    /// Le rang des boîtes de grappe.
    fn arrays(&self) -> Vec<usize> {
        self.gll.boxes.iter().enumerate()
            .filter(|(_, b)| b.size_m().is_some() && b.mass_kg.is_some() && self.gll.is_sub(b).is_ok_and(|sub| self.splays(b, sub).is_some()))
            .map(|(i, _)| i).collect()
    }

    /// Ses cotes, si elles se lisent.
    fn dimensions(&self, id: String, one: &BoxType, kind: SpeakerKind) -> Option<NewSpeaker> {
        let [width, height, depth] = one.size_m()?.map(|v| (v * 1000.0).round());
        let total_vertical_angle = (one.taper_deg() * 10.0).round() / 10.0;
        let new = NewSpeaker { id, name: self.name(one), kind, width, height, depth, total_vertical_angle, mass_kg: one.mass_kg?, rear_gap_mm: one.rear_gap_m().map(|g| (g * 1000.0).round()) };
        Some(blank::plausible(new, self.gll.splays(one).last().copied().unwrap_or(0.0)))
    }

    /// Les trous qu'elle partage avec toutes celles que le fichier lui relie. Ils ne dépendent pas
    /// de ce qui est choisi : deux imports du même fichier vont ensemble.
    fn shared_joint(&self, arrays: &[usize], index: usize) -> Option<SharedJoint> {
        let linked = self.gll.connected(arrays, index);
        let all: Vec<_> = linked.iter().filter_map(|i| self.dimensions(String::new(), &self.gll.boxes[*i], SpeakerKind::LineSource)).collect();
        // Une version à l'avant plus bombé garde sa charnière au même endroit que les autres.
        let place = |i: usize| self.gll.boxes[i].corners.map(|[low, high]| ([high.y - low.y, high.z - low.z, high.z], high.x));
        let (size, front) = place(index)?;
        let same = linked.iter().filter_map(|i| place(*i)).filter(|(s, x)| {
            s.iter().zip(size).all(|(a, b)| (a - b).abs() < 0.003) && (x - front).abs() < 0.04
        });
        let flattest = same.map(|(_, x)| x).fold(front, f64::min);
        let mut joint = SharedJoint::of(&all)?;
        joint.bulge_mm = ((front - flattest) * 1000.0).round();
        Some(joint)
    }

    /// Le nom commun aux versions interchangeables : « K2 » pour K2 70 et K2 110. Seule de son
    /// groupe, ou si un autre groupe s'appelle pareil : le nom de la première.
    fn system(&self, arrays: &[usize], index: usize) -> String {
        let common = |group: &[usize]| {
            let names: Vec<Vec<&str>> = group.iter().map(|i| self.gll.boxes[*i].name.split(' ').collect()).collect();
            let shared = (0..names[0].len()).take_while(|w| names.iter().all(|n| n.get(*w) == names[0].get(*w))).count();
            names[0][..shared].join(" ")
        };
        let groups = self.gll.systems(arrays);
        let Some(mine) = groups.iter().find(|g| g.contains(&index)) else { return self.name(&self.gll.boxes[index]) };
        let name = common(mine);
        let alone = mine.len() == 1 || name.is_empty() || groups.iter().filter(|g| common(g) == name).count() > 1;
        if alone { self.name(&self.gll.boxes[mine[0]]) } else { name }
    }

    /// Relie les boîtes choisies ensemble comme le fichier le prévoit : celles de tailles
    /// différentes, et les angles propres à une paire.
    fn relate(&self, made: &mut [(Part, &BoxType, Vec<u8>)]) {
        let speakers: Vec<(SpeakerModel, &BoxType)> = made.iter().filter_map(|(part, one, _)| match part {
            Part::Speaker(s) => Some((s.as_ref().clone(), *one)),
            Part::Cabinet(_) => None,
        }).collect();
        for (part, upper, _) in made {
            let Part::Speaker(model) = part else { continue };
            let below: Vec<_> = speakers.iter().filter_map(|(lower, one)| {
                let angles = self.gll.joint(upper, one)?;
                check_joint(&model.rigging(), &lower.rigging()).ok().map(|()| (lower, angles))
            }).collect();
            let grid = &mut model.mechanical.splay_grid;
            below.iter().for_each(|(_, angles)| drill(grid, angles));
            let (first, last) = (grid[0], grid[grid.len() - 1]);
            for (lower, angles) in below {
                let range = SplayRange { min_deg: angles[0], max_deg: angles[angles.len() - 1] };
                // Des trous percés pour une autre paire ne lui vont pas : l'application le signale.
                let own = range.min_deg - first > SAME_HOLE_DEG || last - range.max_deg > SAME_HOLE_DEG;
                let known = model.attachments.as_ref().zip(lower.attachments.as_ref()).is_some_and(|(a, b)| a.accept_below(b, true));
                if own || !known {
                    model.compatible_below.push(BelowCompatibility {
                        speaker_model_id: lower.id.clone(), flown: true, stacked: true,
                        recommended_splay: own.then_some(SplayRange { min_deg: (range.min_deg - SAME_HOLE_DEG).max(0.0), max_deg: range.max_deg + SAME_HOLE_DEG }),
                    });
                }
            }
        }
    }

    fn frames(&self) -> Vec<GllFrame> {
        let arrays = self.arrays();
        self.gll.frames.iter().map(|f| {
            let boxes: Vec<usize> = arrays.iter().copied().filter(|i| self.gll.carries(f, &self.gll.boxes[*i])).collect();
            let first = boxes.first().map(|i| &self.gll.boxes[*i]);
            GllFrame {
                name: self.frame_name(f), mass_kg: f.mass_kg, boxes,
                pickups: first.and_then(|b| f.mount(b)).map_or(0, |m| m.pickups.len()),
            }
        }).collect()
    }

    /// « Flown - K2 top » devient « Bumper K2 top », et « Flown » prend le nom de son enceinte.
    fn frame_name(&self, frame: &Frame) -> String {
        let Some(rest) = frame.name.strip_prefix("Flown") else { return frame.name.clone() };
        let rest = rest.trim_start_matches([' ', '-']);
        let first = self.gll.boxes.iter().find(|b| self.gll.carries(frame, b)).map_or("", |b| b.name.as_str());
        // « KARA II 70 » : le dernier nombre est une ouverture.
        let on = first.rsplit_once(' ').filter(|(_, end)| end.chars().all(|c| c.is_ascii_digit())).map_or(first, |(start, _)| start);
        let known = on.split(' ').next().is_some_and(|word| rest.contains(word));
        match (rest, known) {
            ("", _) => format!("Bumper {on}"),
            (_, true) => format!("Bumper {rest}"),
            (_, false) => format!("Bumper {on}, {rest}"),
        }
    }

    /// Le bumper d'un cadre, monté sur les enceintes choisies avec lui.
    fn bumper(&self, wanted: &Wanted, made: &[(Part, &BoxType, Vec<u8>)]) -> Result<BumperModel, String> {
        let frame = self.frame_at(wanted.index)?;
        let name = self.frame_name(frame);
        let on: Vec<(&SpeakerModel, &BoxType)> = made.iter().filter_map(|(part, one, _)| match part {
            Part::Speaker(s) if self.gll.carries(frame, one) => Some((s.as_ref(), *one)),
            _ => None,
        }).collect();
        let Some(((first, one), others)) = on.split_first() else {
            return Err(format!("« {name} » ne porte aucune des enceintes choisies"));
        };
        let mount = frame.mount(one).ok_or_else(|| format!("« {} » : ses cotes sont illisibles", one.name))?;
        let others: Vec<&SpeakerModel> = others.iter().map(|(s, _)| *s).collect();
        let sheet = FrameSheet { pickups: mount.pickups, cg: mount.cg, mass_kg: frame.mass_kg, size: mount.size };
        blank::framed_bumper(&wanted.id, &name, &brand(&self.gll.company), first, &others, &sheet)
    }

    /// Une boîte de grappe, ou une enceinte qui se pose.
    fn part(&self, id: String, index: usize, arrays: &[usize], made: &Converted) -> Result<Part, String> {
        let one = self.at(index)?;
        let [width, height, depth] = one.size_m().ok_or_else(|| format!("« {} » : ses cotes sont illisibles", one.name))?.map(|v| (v * 1000.0).round());
        let (sheet, name, brand) = (&made.sheet, self.name(one), brand(&self.gll.company));
        if let Some(splays) = self.splays(one, sheet.is_sub).filter(|_| arrays.contains(&index)) {
            // Une boîte à courbure constante ne se monte jamais droite.
            let kind = if splays[0] >= 5.0 { SpeakerKind::ConstantCurvature } else { SpeakerKind::LineSource };
            let new = self.dimensions(id.clone(), one, kind).ok_or_else(|| format!("« {} » : ses cotes sont illisibles", one.name))?;
            let joint = self.shared_joint(arrays, index);
            // Trop petite pour qu'on lui propose une accroche : elle se pose, comme les autres.
            if let Ok(mut speaker) = blank::array_box(&new, &brand, splays, sheet.coverage_deg, sheet.band_hz[0].round(), joint.as_ref()) {
                let system = self.system(arrays, index);
                if let Some(a) = &mut speaker.attachments {
                    (a.top, a.bottom) = (Some(system.clone()), Some(system));
                }
                return Ok(Part::Speaker(Box::new(speaker)));
            }
        }
        let cabinet = CabinetModel {
            id, name, brand, width, height, depth,
            kind: if sheet.is_sub { CabinetKind::Subwoofer } else { CabinetKind::PointSource },
            mass_kg: one.mass_kg.unwrap_or(0.0),
            band_hz: sheet.band_hz.map(f64::round),
            coverage_horizontal_deg: sheet.coverage_deg[0],
            coverage_vertical_deg: sheet.coverage_deg[1],
        };
        cabinet.check().map(|()| Part::Cabinet(cabinet))
    }
}

/// Deux angles plus proches passent par le même trou, degrés.
const SAME_HOLE_DEG: f64 = 0.15;

/// Ajoute les angles qui manquent, dans l'ordre.
fn drill(grid: &mut Vec<f64>, angles: &[f64]) {
    for a in angles {
        if grid.iter().all(|g| (g - a).abs() >= SAME_HOLE_DEG) {
            grid.push(*a);
        }
    }
    grid.sort_by(f64::total_cmp);
}

enum Part {
    Speaker(Box<SpeakerModel>),
    Cabinet(CabinetModel),
}

impl Part {
    fn kind(&self) -> EntityKind {
        match self {
            Part::Speaker(_) => SpeakerModel::KIND,
            Part::Cabinet(_) => CabinetModel::KIND,
        }
    }

    fn subject(&self) -> Subject<'_> {
        match self {
            Part::Speaker(s) => Subject::Speaker(s),
            Part::Cabinet(c) => Subject::Cabinet(c),
        }
    }
}

/// « L-ACOUSTICS » s'écrit « L-Acoustics ». Un sigle court reste en capitales.
fn brand(company: &str) -> String {
    let company = company.trim();
    if company.chars().count() <= 4 || company.chars().any(char::is_lowercase) {
        return company.into();
    }
    let mut starts = true;
    company.chars().map(|c| {
        let out = if starts { c } else { c.to_lowercase().next().unwrap_or(c) };
        starts = !c.is_alphabetic();
        out
    }).collect()
}

/// Range le modèle 3D d'une caisse et dit où il se pose. `None` : son dessin ne se ferme pas,
/// l'application montre alors une boîte à ses cotes.
fn store_model(app: &AppHandle, id: &str, one: &BoxType, depth_m: Option<f64>) -> Result<Option<Mesh>, String> {
    one.model(depth_m).map(|stl| {
        let file = files::store_mesh(app, id, "stl", &stl)?;
        Ok(Mesh { file, unit_mm: 1.0, rotation_deg: [0.0; 3], offset_mm: [0.0; 3] })
    }).transpose()
}

/// `None` si annulé.
#[tauri::command]
pub async fn pick_gll(app: AppHandle) -> Result<Option<PathBuf>, String> {
    let dialog = app.dialog().file().set_title("Choisir un GLL").add_filter("GLL d'EASE", EXTENSIONS);
    dialog.blocking_pick_file().map(|f| f.into_path().map_err(|e| e.to_string())).transpose()
}

fn read(path: &Path) -> Result<Gll, String> {
    let failed = |e: std::io::Error| e.to_string();
    if std::fs::metadata(path).map_err(failed)?.len() > MAX_FILE_BYTES {
        return Err(format!("il dépasse {} Mo", MAX_FILE_BYTES >> 20));
    }
    Gll::read(std::fs::read(path).map_err(failed)?)
}

/// Ouvre un GLL et dit ce qu'il contient.
#[tauri::command(async)]
pub fn open_gll(open: State<OpenGll>, path: PathBuf) -> Result<GllContent, String> {
    let file = name_of(&path);
    let gll = read(&path).map_err(|e| unreadable(&file, e))?;
    present(&open, Opened { file, gll, origin: None }, None, vec![])
}

fn unreadable(file: &str, e: String) -> String {
    format!("« {file} » ne s'ouvre pas : {e}")
}

/// Un GLL déjà en mémoire.
pub fn parse(file: String, bytes: Vec<u8>) -> Result<Opened, String> {
    let gll = Gll::read(bytes).map_err(|e| unreadable(&file, e))?;
    Ok(Opened { file, gll, origin: None })
}

/// Le garde ouvert, et dit ce qu'il contient.
pub fn present(open: &OpenGll, opened: Opened, origin: Option<Origin>, imported: Vec<String>) -> Result<GllContent, String> {
    let opened = Opened { origin, ..opened };
    let boxes = opened.gll.boxes.iter().map(|b| GllBox {
        name: opened.name(b), detail: b.detail.clone(), size_mm: b.size_m().map(|s| s.map(|v| (v * 1000.0).round())),
        mass_kg: b.mass_kg, sources: b.sources.len(), refusal: opened.gll.refusal(b),
    }).collect();
    let (file, company, frames) = (opened.file.clone(), opened.gll.company.clone(), opened.frames());
    Ok(GllContent { ticket: open.keep(opened)?, file, company, boxes, frames, imported })
}

/// Rend la mémoire du fichier.
#[tauri::command]
pub fn close_gll(open: State<OpenGll>, ticket: u32) -> Result<(), String> {
    let mut kept = open.0.lock().map_err(|e| e.to_string())?;
    if kept.0 == ticket {
        kept.1 = None;
    }
    Ok(())
}

/// Que faire d'une caisse ou d'un cadre choisi.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    /// La bibliothèque n'a rien de ce nom.
    Add,
    /// Garde l'identifiant de la pièce du même nom, et ce que l'utilisateur y a ajouté.
    Replace,
    /// À côté de l'autre, sous un nom numéroté.
    Copy,
    /// Celle de la bibliothèque reste telle quelle. Un bumper importé peut quand même s'y monter.
    Keep,
}

#[derive(Deserialize)]
pub struct Wanted {
    index: usize,
    /// Identifiant de la nouvelle pièce, choisi par l'interface, ou de celle qui existe déjà.
    id: String,
    action: Action,
}

/// La pièce de la bibliothèque qui porte déjà le nom d'une caisse ou d'un cadre.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Existing {
    kind: EntityKind,
    id: String,
    brand: String,
    /// Le nom que prendrait une copie.
    copy_name: String,
    /// Faux si l'une s'accroche et l'autre se pose : elles ne se remplacent pas.
    replaceable: bool,
}

#[derive(Serialize)]
pub struct AllExisting {
    boxes: Vec<Option<Existing>>,
    frames: Vec<Option<Existing>>,
}

/// Une pièce rangée : famille, identifiant, nom, marque.
type Shelved = (EntityKind, String, String, String);

fn shelved(app: &AppHandle) -> Result<Vec<Shelved>, String> {
    let speakers = persistence::list::<SpeakerModel>(app)?.into_iter().map(|s| (EntityKind::Speakers, s.id, s.name, s.brand));
    let cabinets = persistence::list::<CabinetModel>(app)?.into_iter().map(|c| (EntityKind::Cabinets, c.id, c.name, c.brand));
    let bumpers = persistence::list::<BumperModel>(app)?.into_iter().map(|b| (EntityKind::Bumpers, b.id, b.name, b.brand));
    Ok(speakers.chain(cabinets).chain(bumpers).collect())
}

/// Les identifiants des pièces qu'un GLL peut donner.
pub fn part_ids(app: &AppHandle) -> Result<BTreeSet<String>, String> {
    Ok(shelved(app)?.into_iter().map(|p| p.1).collect())
}

/// « K1 (1) », ou le premier numéro libre.
fn numbered(name: &str, taken: impl Fn(&str) -> bool) -> String {
    (1..).map(|n| format!("{name} ({n})")).find(|n| !taken(n)).expect("il reste toujours un numéro")
}

/// La pièce de ce nom, de la même marque de préférence : l'utilisateur a pu la changer. Une
/// pièce livrée avec le logiciel ne se remplace pas : elle ne compte pas.
fn existing(library: &[Shelved], name: &str, brand: &str, bumper: bool) -> Option<Existing> {
    let builtin = persistence::builtin_ids();
    let same = |p: &&Shelved| {
        (p.0 == EntityKind::Bumpers) == bumper && p.2.trim() == name.trim() && !builtin.get(&p.0).is_some_and(|ids| ids.contains(&p.1))
    };
    let (kind, id, _, theirs) = library.iter().filter(same).min_by_key(|p| (p.3 != brand, &p.1))?;
    let copy_name = numbered(name.trim(), |n| library.iter().any(|p| p.2.trim() == n));
    Some(Existing { kind: *kind, id: id.clone(), brand: theirs.clone(), copy_name, replaceable: true })
}

/// Ce que la bibliothèque a déjà sous le nom de ces caisses et de ces cadres.
#[tauri::command(async)]
pub fn find_gll_existing(app: AppHandle, open: State<OpenGll>, ticket: u32, boxes: Vec<usize>, frames: Vec<usize>) -> Result<AllExisting, String> {
    let (opened, library) = (open.get(ticket)?, shelved(&app)?);
    let (brand, arrays) = (brand(&opened.gll.company), opened.arrays());
    let same_kind = |i: &usize, e: Existing| Existing { replaceable: (e.kind == EntityKind::Speakers) == arrays.contains(i), ..e };
    Ok(AllExisting {
        boxes: boxes.iter().map(|i| Ok(existing(&library, &opened.name(opened.at(*i)?), &brand, false).map(|e| same_kind(i, e)))).collect::<Result<_, String>>()?,
        frames: frames.iter().map(|i| Ok(existing(&library, &opened.frame_name(opened.frame_at(*i)?), &brand, true))).collect::<Result<_, String>>()?,
    })
}

/// Vérifie que le choix vaut toujours, et rend le nom que prendra la pièce.
fn settled(library: &[Shelved], wanted: &Wanted, name: String, brand: &str, bumper: bool) -> Result<String, String> {
    check_id(&wanted.id)?;
    let found = existing(library, &name, brand, bumper);
    match wanted.action {
        Action::Replace | Action::Keep if found.as_ref().is_none_or(|f| f.id != wanted.id) => {
            Err(format!("« {name} » a changé dans la bibliothèque : recommence l'import"))
        }
        Action::Replace | Action::Keep => Ok(name),
        _ if library.iter().any(|p| p.1 == wanted.id) => Err("cet identifiant est déjà pris".into()),
        Action::Copy => Ok(found.map_or(name, |f| f.copy_name)),
        Action::Add => Ok(name),
    }
}

/// Garde de l'ancienne fiche ce que le fichier ne sait pas : marque, étiquettes, et montages avec
/// des pièces qui ne sont pas dans cet import.
fn take_over(new: &mut SpeakerModel, old: SpeakerModel, imported: &[String]) {
    new.tags = old.tags;
    if !old.brand.is_empty() {
        new.brand = old.brand;
    }
    new.compatible_below.extend(old.compatible_below.into_iter().filter(|c| !imported.contains(&c.speaker_model_id)));
}

fn take_over_bumper(new: &mut BumperModel, old: BumperModel, imported: &[String]) {
    (new.tags, new.bumper_bar_id) = (old.tags, old.bumper_bar_id);
    if !old.brand.is_empty() {
        new.brand = old.brand;
    }
    new.compatible_speakers.extend(old.compatible_speakers.into_iter().filter(|c| !imported.contains(&c.speaker_model_id)));
}

/// Fait une enceinte de chaque caisse choisie : cotes, masse, bande, modèle 3D et ballon. Les
/// cadres choisis deviennent des bumpers qui se montent dessus.
#[tauri::command(async)]
pub fn import_gll_cabinets(app: AppHandle, open: State<OpenGll>, ticket: u32, wanted: Vec<Wanted>, frames: Vec<Wanted>) -> Result<(), String> {
    let (opened, library) = (open.get(ticket)?, shelved(&app)?);
    let brand = brand(&opened.gll.company);
    let arrays = opened.arrays();
    // Tout se convertit avant d'écrire : un refus ne laisse pas la moitié du choix.
    let mut made = wanted.iter().map(|w| {
        let one = opened.at(w.index)?;
        let name = settled(&library, w, opened.name(one), &brand, false)?;
        let converted = opened.gll.convert(one, &opened.file, None)?;
        let mut part = opened.part(w.id.clone(), w.index, &arrays, &converted)?;
        match &mut part {
            Part::Speaker(s) => s.name = name,
            Part::Cabinet(c) => c.name = name,
        }
        Ok((part, one, converted.grain))
    }).collect::<Result<Vec<_>, String>>()?;
    opened.relate(&mut made);
    let mut bumpers = Vec::new();
    for w in frames.iter().filter(|w| w.action != Action::Keep) {
        let name = settled(&library, w, opened.frame_name(opened.frame_at(w.index)?), &brand, true)?;
        let mut bumper = opened.bumper(w, &made)?;
        bumper.name = name;
        if w.action == Action::Replace {
            let imported: Vec<String> = made.iter().map(|(p, ..)| p.subject().id().to_string()).collect();
            take_over_bumper(&mut bumper, persistence::load(&app, &w.id)?, &imported);
        }
        bumpers.push(bumper);
    }
    let ids: Vec<String> = wanted.iter().map(|w| w.id.clone()).collect();
    let mut ready = Vec::new();
    for ((mut part, one, grain), w) in made.into_iter().zip(&wanted).filter(|(_, w)| w.action != Action::Keep) {
        let mut before = None;
        if w.action == Action::Replace {
            let known = library.iter().any(|p| p.1 == w.id && p.0 == part.kind());
            match &mut part {
                Part::Speaker(new) if known => take_over(new, persistence::load(&app, &w.id)?, &ids),
                Part::Cabinet(new) if known => {
                    let old: CabinetModel = persistence::load(&app, &w.id)?;
                    if !old.brand.is_empty() {
                        new.brand = old.brand;
                    }
                }
                _ => return Err(format!("« {} » n'est pas du même type que la tienne : garde les deux", part.subject().name())),
            }
            // Les relevés faits sur cette enceinte restent les siens.
            before = Some(files::load(&app, &w.id)?).filter(|d| !d.measurements.is_empty());
        }
        let data: SpeakerData = before.unwrap_or_else(|| part.subject().new_data());
        ready.push((part, one, grain, data));
    }
    // Un éditeur ouvert enregistrerait l'ancienne version par-dessus.
    let replaced = |all: &[Wanted]| all.iter().filter(|w| w.action == Action::Replace).map(|w| w.id.clone()).collect::<Vec<_>>();
    for id in replaced(&wanted).iter().chain(&replaced(&frames)) {
        for kind in [EntityKind::Speakers, EntityKind::Bumpers] {
            if let Some(window) = editor::find(&app, kind, id) {
                window.destroy().map_err(|e| e.to_string())?;
            }
        }
    }
    for (part, one, grain, mut data) in ready {
        let id = part.subject().id().to_string();
        data.balloons = Some(files::store_balloons(&app, &id, &grain, opened.file.clone())?);
        data.mesh = store_model(&app, &id, one, None)?;
        files::save(&app, &data)?;
        match &part {
            Part::Speaker(s) => persistence::save(&app, s.as_ref())?,
            Part::Cabinet(c) => persistence::save(&app, c)?,
        }
        app.emit("speaker-data-saved", id).map_err(|e| e.to_string())?;
    }
    bumpers.iter().try_for_each(|b| persistence::save(&app, b))?;
    if let Some(origin) = &opened.origin {
        let taken = wanted.iter().chain(&frames).filter(|w| w.action != Action::Keep).map(|w| w.id.clone());
        // Les pièces sont là : au pire, la prochaine version ne sera pas signalée.
        if let Err(e) = online::remember(&app, origin, taken) {
            eprintln!("gll-online.json : {e}");
        }
    }
    announce(&app)
}

#[derive(Serialize)]
pub struct Given {
    balloons: BalloonFile,
    mesh: Option<Mesh>,
}

/// Donne à une fiche le ballon d'une caisse, et son modèle 3D si elle n'en a pas (`with_model`).
/// `depth_mm` : la profondeur de la fiche, pour que les faces avant coïncident.
#[tauri::command(async)]
pub fn import_gll_balloons(
    app: AppHandle, open: State<OpenGll>, ticket: u32, index: usize, speaker_id: String, depth_mm: f64, with_model: bool,
) -> Result<Given, String> {
    let opened = open.get(ticket)?;
    let one = opened.at(index)?;
    let depth_m = Some(depth_mm / 1000.0).filter(|d| *d > 0.0);
    let made = opened.gll.convert(one, &opened.file, depth_m)?;
    Ok(Given {
        balloons: files::store_balloons(&app, &speaker_id, &made.grain, format!("{} · {}", opened.file, opened.name(one)))?,
        mesh: if with_model { store_model(&app, &speaker_id, one, depth_m)? } else { None },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shelf(all: &[(EntityKind, &str, &str, &str)]) -> Vec<Shelved> {
        all.iter().map(|(k, id, name, brand)| (*k, id.to_string(), name.to_string(), brand.to_string())).collect()
    }

    #[test]
    fn a_part_of_the_same_name_is_found_again() {
        use EntityKind::{Bumpers, Speakers};
        let library = shelf(&[
            (Speakers, "a", "K1", "Autre"), (Speakers, "b", "K1", "L-Acoustics"), (Speakers, "c", "K1 (1)", "L-Acoustics"),
            (Bumpers, "d", "K2", ""), (Speakers, "sa303-isophase", "Livrée", "Sound Agency"),
        ]);
        let found = existing(&library, "K1", "L-Acoustics", false).unwrap();
        assert_eq!((found.id.as_str(), found.copy_name.as_str()), ("b", "K1 (2)"));
        assert!(existing(&library, "K2", "", false).is_none(), "un bumper n'est pas une enceinte");
        assert_eq!(existing(&library, "K2", "L-Acoustics", true).unwrap().id, "d", "la marque a pu être changée");
        let builtin = persistence::builtin_ids()[&Speakers][0].clone();
        assert!(existing(&shelf(&[(Speakers, &builtin, "X", "")]), "X", "", false).is_none());
    }

    #[test]
    fn each_choice_still_holds_when_it_is_written() {
        let library = shelf(&[(EntityKind::Speakers, "a", "K1", "L")]);
        let name = |id: &str, action| settled(&library, &Wanted { index: 0, id: id.into(), action }, "K1".into(), "L", false);
        assert_eq!(name("a", Action::Replace).unwrap(), "K1");
        assert_eq!(name("a", Action::Keep).unwrap(), "K1");
        assert_eq!(name("neuve", Action::Copy).unwrap(), "K1 (1)");
        assert!(name("autre", Action::Replace).is_err(), "elle a disparu depuis");
        assert!(name("a", Action::Copy).is_err() && name("a", Action::Add).is_err(), "rien ne s'écrase sans le dire");
    }

    #[test]
    fn a_replaced_part_keeps_what_the_file_does_not_know() {
        let below = |id: &str| BelowCompatibility { speaker_model_id: id.into(), flown: true, stacked: true, recommended_splay: None };
        let new = NewSpeaker {
            id: "a".into(), name: "K1".into(), kind: SpeakerKind::LineSource, width: 1000.0, height: 400.0, depth: 500.0,
            total_vertical_angle: 0.0, mass_kg: 50.0, rear_gap_mm: None,
        };
        let mut old = blank::speaker(&new).unwrap();
        (old.brand, old.tags) = ("La mienne".into(), vec!["parc".into()]);
        old.compatible_below = vec![below("a"), below("ailleurs")];
        let mut model = blank::array_box(&new, "Fichier", vec![0.0], [90.0, 10.0], 50.0, None).unwrap();
        model.compatible_below = vec![below("a")];
        take_over(&mut model, old, &["a".into()]);
        assert_eq!((model.brand.as_str(), model.tags.len(), model.to_confirm), ("La mienne", 1, true));
        let ids: Vec<_> = model.compatible_below.iter().map(|c| c.speaker_model_id.as_str()).collect();
        assert_eq!(ids, ["a", "ailleurs"]);
    }

    #[test]
    fn a_brand_in_capitals_reads_like_a_name() {
        let all = ["L-ACOUSTICS", " MEYER SOUND ", "RCF", "d&b audiotechnik", ""].map(brand);
        assert_eq!(all, ["L-Acoustics", "Meyer Sound", "RCF", "d&b audiotechnik", ""]);
    }

    #[test]
    fn an_angle_next_to_another_is_the_same_hole() {
        let mut grid = vec![0.1, 1.0, 30.0];
        super::drill(&mut grid, &[0.03, 20.0, 1.05]);
        assert_eq!(grid, [0.1, 1.0, 20.0, 30.0]);
    }
}
