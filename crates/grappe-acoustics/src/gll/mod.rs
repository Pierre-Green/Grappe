//! Lire un fichier `.gll` d'EASE : ses caisses, et le ballon complexe de leurs sources.
//!
//! Le format n'est pas publié. `docs/format-gll.md` dit ce qui en a été compris, et comment
//! chaque convention a été vérifiée. Le lecteur refuse ce qu'il ne reconnaît pas plutôt que
//! de le deviner : un ballon faux ne se voit pas.
//!
//! `grain` en tire un `.grain` ordinaire, dans le repère de l'application.

mod drawing;
mod family;
mod filter;
mod frame;
mod grain;
mod models;
mod raw;

pub use frame::{Frame, FrameSize, Mount};
pub use grain::{Converted, Sheet};
pub use models::{Model, ModelKind};

use super::balloons::Complex;
use drawing::Drawing;
use filter::Filter;
use glam::{DQuat, DVec3};
use raw::Reader;
use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// Un fichier ouvert. Les ballons ne se décodent qu'à la demande : un fichier peut décrire
/// mille configurations de la même enceinte.
pub struct Gll {
    bytes: Vec<u8>,
    pub company: String,
    pub boxes: Vec<BoxType>,
    /// Ceux qui se suspendent.
    pub frames: Vec<Frame>,
    definitions: BTreeMap<String, Definition>,
    links: Vec<Link>,
    filters: BTreeMap<String, Option<Filter>>,
}

/// Deux caisses qui s'accrochent l'une sous l'autre, et sous quels angles, degrés.
struct Link {
    upper: String,
    lower: String,
    splays: Vec<f64>,
}

/// Une caisse, dans une de ses configurations.
#[derive(Clone, Debug)]
pub struct BoxType {
    pub name: String,
    pub detail: String,
    /// Celles que joue le premier préréglage.
    pub sources: Vec<Placed>,
    /// Son nom, s'il y en a d'autres.
    pub preset: Option<String>,
    /// Coins de la caisse, repère du `.grain`, m. `None` : dessin absent ou illisible.
    pub corners: Option<[DVec3; 2]>,
    drawing: Option<Drawing>,
    /// Dessinée dix fois trop petite dans le fichier.
    enlarged: bool,
    pub mass_kg: Option<f64>,
    /// D'une boîte à celle du dessous, quand elles sont droites. L'origine d'une boîte est le
    /// point sur lequel elle tourne.
    next: Option<DVec3>,
}

/// Une source dans sa caisse. Repère du `.grain` : x avant, y gauche, z haut.
#[derive(Clone, Debug)]
pub struct Placed {
    pub definition: String,
    pub position: DVec3,
    pub orientation: DQuat,
    /// Vide : aucun.
    filter: String,
}

/// Où trouver une source dans le fichier, et sa réponse dans l'axe.
struct Definition {
    grid: Meridians,
    first: usize,
    axis: Response,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Meridians {
    symmetry: &'static str,
    polar_step_deg: f64,
    /// Premier méridien, l'écart entre deux, et combien. Le méridien 0 est à gauche, 90 en haut.
    start_deg: f64,
    step_deg: f64,
    count: usize,
    /// Mesurée devant seulement : l'enceinte est encastrée, rien ne part derrière.
    front_only: bool,
}

impl Meridians {
    /// Le code de symétrie du fichier. Le nombre de directions doit s'y accorder.
    fn new(code: u32, front_only: bool, steps: [f64; 2], directions: usize) -> Result<Self, String> {
        let [step_deg, polar_step_deg] = steps;
        let turn = 360.0 / step_deg;
        // 90° : seuls les plans horizontal et vertical sont mesurés.
        let round = step_deg == 90.0 || (1.0..=30.0).contains(&step_deg) && (turn / 4.0).fract() == 0.0;
        if !round || !(1.0..=30.0).contains(&polar_step_deg) || (90.0 / polar_step_deg).fract() != 0.0 {
            return Err(format!("grille de {step_deg}° sur {polar_step_deg}° pas encore prise en charge"));
        }
        let n = turn as usize;
        let (symmetry, start_deg, count) = match code {
            0 => ("axial", 0.0, 1),
            1 => ("quarter", 0.0, n / 4 + 1),
            2 => ("top_bottom", 0.0, n / 2 + 1),
            3 => ("left_right", 90.0, n / 2 + 1),
            4 => ("none", 0.0, n),
            _ => return Err(format!("symétrie de code {code} pas encore prise en charge")),
        };
        let out = Self { symmetry, polar_step_deg, step_deg, start_deg, count, front_only };
        if directions != out.directions() {
            return Err(format!("{directions} directions là où sa symétrie en demande {}", out.directions()));
        }
        Ok(out)
    }

    /// Angles à l'axe d'un méridien, pôles compris.
    fn polars(&self) -> usize {
        (180.0 / self.polar_step_deg).round() as usize + 1
    }

    /// Mesurée dans deux plans seulement, l'horizontal et le vertical.
    fn two_planes(&self) -> bool {
        self.step_deg == 90.0 && self.count > 1
    }

    /// En combien couper l'écart entre deux méridiens, pour que le ballon reste rond entre deux plans.
    fn parts(&self) -> usize {
        if self.two_planes() { 9 } else { 1 }
    }

    /// Les méridiens du ballon écrit.
    fn written(&self) -> usize {
        let closed = self.symmetry == "none";
        (self.count - usize::from(!closed)) * self.parts() + usize::from(!closed)
    }

    /// Le dernier angle écrit d'un méridien.
    fn last(&self) -> usize {
        (if self.front_only { 90.0 } else { 180.0 } / self.polar_step_deg).round() as usize
    }

    /// Combien d'angles un méridien a en propre : les pôles ne sont écrits qu'une fois, et de
    /// côté, à 90°, il n'y a pas de pôle.
    fn own(&self) -> usize {
        if self.front_only { self.last() } else { self.last() - 1 }
    }

    fn directions(&self) -> usize {
        1 + self.last() + (self.count - 1) * self.own()
    }

    /// Rang dans le fichier : tout le premier méridien, pôles compris, puis les autres sans.
    /// `None` : derrière une enceinte encastrée.
    fn row(&self, polar: usize, meridian: usize) -> Option<usize> {
        if polar > self.last() {
            None
        } else if polar == 0 || polar > self.own() || meridian == 0 {
            Some(polar)
        } else {
            Some(self.last() + (meridian - 1) * self.own() + polar)
        }
    }
}

/// Niveau et phase par fréquence, retard à part.
#[derive(Clone, Debug)]
struct Response {
    frequencies: Vec<f64>,
    levels_db: Vec<f64>,
    phases: Vec<f64>,
    delay_s: f64,
}

impl Response {
    /// La réponse complexe à la ligne `i`, `removed_s` de retard en moins.
    fn at(&self, i: usize, removed_s: f64) -> Complex {
        let turned = self.phases[i] - TAU * self.frequencies[i] * (self.delay_s - removed_s);
        Complex::from_polar(10f64.powf(self.levels_db[i] / 20.0), turned)
    }

    /// Le même niveau partout : aucune enceinte ne fait ça.
    fn is_flat(&self) -> bool {
        let (low, high) = self.levels_db.iter().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        high - low < 3.0
    }
}

/// Les seules versions vues, et donc vérifiées.
const VERSION: u32 = 6;
/// Le nom du format, puis les empreintes ; le contenu commence après.
const HEAD: &str = "EASE_GLL";
const CONTENT: usize = 0x3e;

/// Vu depuis l'enceinte, le fichier a x à gauche, y vers l'arrière et z en haut.
fn turned([x, y, z]: [f64; 3]) -> DVec3 {
    DVec3::new(-y, x, z)
}

impl Gll {
    pub fn read(bytes: Vec<u8>) -> Result<Self, String> {
        let mut head = Reader::new(&bytes);
        let known = head.take(4).is_ok_and(|b| b == b"EGLL") && head.u32().is_ok() && head.text().is_ok_and(|t| t == HEAD);
        if !known {
            return Err("ce n'est pas un fichier GLL d'EASE".into());
        }
        let version = head.u32()?;
        if version != VERSION {
            return Err(format!("GLL de version {version} : seule la version {VERSION} est prise en charge"));
        }
        head.skip_to(CONTENT)?;
        let mut file = head.chunk()?;
        file.text()?;
        file.f64()?;
        file.text()?;
        file.u32()?;
        let company = file.text()?;
        for _ in 0..5 {
            file.text()?;
        }
        file.u32()?;
        let mut main = file.chunk()?;
        main.chunk()?; // Images.
        let boxes = main.list()?.into_iter().map(read_box).collect::<Result<Vec<_>, _>>()?;
        let frames = main.chunk().and_then(|c| c.items()).map(|l| l.into_iter().filter_map(|f| Frame::read(f).ok().flatten()).collect()).unwrap_or_default();
        // Des cadres ou des accouplements illisibles n'empêchent pas de lire les ballons.
        let links = main.chunk().and_then(|c| c.items()).map(|l| l.into_iter().filter_map(|l| read_link(l).ok()).collect()).unwrap_or_default();
        main.chunk()?;
        let definitions = main.list()?.into_iter().map(read_definition).collect::<Result<BTreeMap<_, _>, _>>()?;
        main.chunk()?;
        let filters = main.list()?.into_iter().map(|mut f| {
            f.text()?;
            let key = f.text()?;
            Filter::read(&mut f).map_err(|e| format!("filtre « {key} » : {e}")).map(|filter| (key, filter))
        }).collect::<Result<BTreeMap<_, _>, String>>()?;
        if let Some(lost) = boxes.iter().flat_map(|b| &b.sources).find(|s| !s.filter.is_empty() && !filters.contains_key(&s.filter)) {
            return Err(format!("GLL incomplet : le filtre « {} » manque", lost.filter));
        }
        if let Some(lost) = boxes.iter().flat_map(|b| &b.sources).find(|s| !definitions.contains_key(&s.definition)) {
            return Err(format!("GLL incomplet : la source « {} » manque", lost.definition));
        }
        Ok(Self { company, boxes, frames, definitions, links, filters, bytes })
    }

    /// Pourquoi cette caisse ne donne pas d'enceinte. `None` : elle en donne une.
    pub fn refusal(&self, one: &BoxType) -> Option<&'static str> {
        // EASE veut une source partout : une barre d'accroche en a une fausse, au trait plat. Des
        // subs aussi, dont le constructeur n'a pas donné le ballon.
        let plays = |s: &Placed| {
            let axis = &self.definitions[&s.definition].axis;
            axis.frequencies.len() > 24 && !axis.is_flat()
        };
        if !one.sources.iter().any(plays) {
            return Some("n'a pas de ballon dans ce fichier");
        }
        // Ramenée à plat devant elle, c'est-à-dire dans son dos, elle jouerait beaucoup trop fort.
        let backwards = one.sources.iter().all(|s| (s.orientation * DVec3::X).x < 0.0);
        backwards.then_some("sub arrière d'un montage cardioïde : importe le sub normal, le montage se fait dans le projet")
    }

    /// Les angles sous lesquels cette caisse s'accroche à une autre, degrés. Vide : elle se pose
    /// seule. Ceux entre deux pareilles d'abord ; sinon, ceux avec toutes ses voisines.
    pub fn splays(&self, one: &BoxType) -> Vec<f64> {
        let is_box = |key: &String| self.boxes.iter().any(|b| b.detail == *key && self.refusal(b).is_none());
        let about = |l: &&Link| (l.upper == one.detail || l.lower == one.detail) && is_box(&l.upper) && is_box(&l.lower);
        let all: Vec<&Link> = self.links.iter().filter(about).collect();
        let own: Vec<&Link> = all.iter().copied().filter(|l| l.upper == l.lower).collect();
        let mut out: Vec<f64> = if own.is_empty() { all } else { own }.iter().flat_map(|l| l.splays.iter().copied()).collect();
        out.retain(|s| (0.0..=60.0).contains(s));
        out.sort_by(f64::total_cmp);
        out.dedup();
        out
    }

    /// Toutes les directions d'une source, dans l'ordre du fichier, relatives à son axe.
    fn directions(&self, d: &Definition) -> Result<Vec<Response>, String> {
        let mut from = Reader::at(&self.bytes, d.first);
        (0..d.grid.directions()).map(|_| read_response(&mut from)).collect()
    }
}

fn read_box(mut b: Reader) -> Result<BoxType, String> {
    let (name, detail) = (b.text()?, b.text()?);
    let all = b.list()?.into_iter().map(|mut s| {
        let definition = s.text()?;
        let position = turned([s.f64()?, s.f64()?, s.f64()?]);
        let [side, up, roll] = [s.f64()?, s.f64()?, s.f64()?];
        // Tournée et penchée à la fois : on ne sait pas laquelle des deux vient d'abord.
        if roll.sin().abs() > 1e-6 && (side.abs() > 1e-6 || up.abs() > 1e-6) {
            return Err(format!("« {name} » : source tournée et penchée à la fois, pas encore prise en charge"));
        }
        let orientation = DQuat::from_rotation_z(side) * DQuat::from_rotation_y(-up) * DQuat::from_rotation_x(roll);
        if !position.is_finite() || !orientation.is_finite() {
            return Err(format!("« {name} » : place d'une source illisible"));
        }
        s.text()?;
        Ok((s.text()?, Placed { definition, position, orientation, filter: String::new() }))
    }).collect::<Result<Vec<_>, String>>()?;
    let mut presets = b.list()?;
    let several = presets.len() > 1;
    let (mut preset, mut played) = (None, BTreeMap::new());
    if let Some(first) = presets.first_mut() {
        let name = first.text()?;
        preset = several.then_some(name);
        first.text()?;
        // Chaque entrée de l'enceinte dit quelles sources elle alimente, et par quel filtre.
        for mut input in first.list()? {
            input.text()?;
            for _ in 0..input.u32()? {
                played.insert(input.text()?, input.text()?);
            }
        }
    }
    let sources = all.into_iter().filter_map(|(key, s)| Some(Placed { filter: played.get(&key)?.clone(), ..s })).collect();
    let mut drawing = b.chunk().and_then(Drawing::read).ok();
    let mass_kg = b.last_f64(3).filter(|m| *m > 0.0 && *m < 5000.0);
    let next = || Some(turned([b.last_f64(12)?, b.last_f64(11)?, b.last_f64(10)?]));
    let next = next().filter(|p| p.is_finite());
    // Plus dense que du plomb et haute de quelques centimètres : son dessin est en centimètres
    // pris pour des décimètres. Vu une fois.
    let enlarged = drawing.as_ref().and_then(|d| d.corners().ok()).zip(mass_kg).is_some_and(|([low, high], mass)| {
        let size = high - low;
        size.max_element() < 0.1 && mass > 11_000.0 * size.element_product()
    });
    if let Some(drawing) = drawing.as_mut().filter(|_| enlarged) {
        drawing.enlarge(10.0);
    }
    Ok(BoxType {
        corners: drawing.as_ref().and_then(|d| d.corners().ok()),
        drawing, enlarged, mass_kg, next,
        name, detail, sources, preset,
    })
}

/// La caisse du dessus (ou un cadre), celle du dessous, la barre concernée, puis chaque angle
/// avec son étiquette.
fn read_link(mut l: Reader) -> Result<Link, String> {
    let (upper, lower) = (l.text()?, l.text()?);
    l.text()?;
    let splays = l.list()?.into_iter().map(|mut a| {
        a.text()?;
        Ok((a.f64()?.to_degrees() * 100.0).round() / 100.0)
    }).collect::<Result<_, String>>()?;
    Ok(Link { upper, lower, splays })
}

fn read_definition(mut d: Reader) -> Result<(String, Definition), String> {
    let key = d.text()?;
    let failed = |e: String| format!("source « {key} » : {e}");
    let mut one = || -> Result<Definition, String> {
        let mut d = d.chunk()?;
        for _ in 0..3 {
            d.text()?;
        }
        d.f64()?;
        d.f64()?;
        d.u32()?;
        let mut balloon = d.chunk()?;
        balloon.u32()?;
        let mut header = balloon.chunk()?;
        let code = header.u32()?;
        let front_only = match header.u32()? {
            0 => false,
            1 => true,
            other => return Err(format!("étendue de code {other} pas encore prise en charge")),
        };
        let steps = [header.f64()?, header.f64()?];
        let grid = Meridians::new(code, front_only, steps, balloon.u32()? as usize)?;
        let first = balloon.position();
        for _ in 0..grid.directions() {
            balloon.chunk()?;
        }
        // La réponse dans l'axe suit le bloc des directions, après un entier et un niveau de référence.
        d.take(12)?;
        Ok(Definition { grid, first, axis: read_response(&mut d)? })
    };
    let read = one().map_err(failed)?;
    Ok((key, read))
}

fn read_response(from: &mut Reader) -> Result<Response, String> {
    let mut r = from.chunk()?;
    let (per_octave, first, count) = (r.u32()?, r.f64()?, r.u32()? as usize);
    if !(1..=96).contains(&per_octave) || !(1.0..100_000.0).contains(&first) || !(1..=4096).contains(&count) {
        return Err("axe des fréquences illisible".into());
    }
    let mut both = r.chunk()?;
    let levels_db = both.packed(count)?.into_iter().map(|v| v as f64 / 100.0).collect();
    let phases = both.packed(count)?.into_iter().map(|v| v as f64 / 1000.0).collect();
    let delay_s = r.f64()?;
    if !delay_s.is_finite() || delay_s.abs() > 10.0 {
        return Err("retard illisible".into());
    }
    let frequencies = (0..count).map(|i| first * 2f64.powf(i as f64 / f64::from(per_octave))).collect();
    Ok(Response { frequencies, levels_db, phases, delay_s })
}
