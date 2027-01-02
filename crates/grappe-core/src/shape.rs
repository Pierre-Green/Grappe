//! La forme d'un modèle 3D du projet, telle que le calcul la lit : ses grandes faces planes.
//!
//! Ne lit que le GLB allégé qu'écrit l'application (`src/lib/glb.ts`) : des triangles en
//! flottants 32 bits, sans compression ni transformation. Il est posé comme le dessine
//! `placeScenery` (`src/lib/scenery.ts`) : les deux doivent rester d'accord.

use crate::scene::Scenery;
use glam::{DAffine3, DMat3, DVec3};
use grappe_acoustics::reflection::{Face, Open};
use serde::Deserialize;
use std::collections::HashMap;
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

/// Un modèle à son unité, pas encore posé.
#[derive(Debug)]
pub struct Shape {
    pub(crate) points: Vec<DVec3>,
    pub(crate) triangles: Vec<[usize; 3]>,
    faces: Vec<Face>,
    /// Faces planes laissées de côté, trop nombreuses.
    dropped: usize,
}

/// Les formes des modèles 3D d'une scène, par identifiant d'objet.
#[derive(Debug, Default)]
pub struct ShapeLibrary {
    pub shapes: HashMap<String, Arc<Shape>>,
    /// Ce qui n'a pas pu être lu, une phrase chacun.
    pub problems: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Glb {
    meshes: Vec<Mesh>,
    accessors: Vec<Accessor>,
    buffer_views: Vec<View>,
}
#[derive(Deserialize)]
struct Mesh {
    primitives: Vec<Primitive>,
}
#[derive(Deserialize)]
struct Primitive {
    attributes: Attributes,
    indices: usize,
}
#[derive(Deserialize)]
struct Attributes {
    #[serde(rename = "POSITION")]
    position: usize,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Accessor {
    buffer_view: usize,
    #[serde(default)]
    byte_offset: usize,
    component_type: u32,
    count: usize,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct View {
    #[serde(default)]
    byte_offset: usize,
}

const FLOAT: u32 = 5126;
const UINT: u32 = 5125;

fn triangles(bytes: &[u8]) -> Option<(Vec<DVec3>, Vec<[usize; 3]>)> {
    let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    if word(0)? != 0x4654_6C67 || word(4)? != 2 {
        return None;
    }
    let json_length = word(12)? as usize;
    let json: Glb = serde_json::from_slice(bytes.get(20..20usize.checked_add(json_length)?)?).ok()?;
    let body = bytes.get(28usize.checked_add(json_length)?..)?;
    let words = |index: usize, kind: u32, each: usize| -> Option<Vec<[u8; 4]>> {
        let a = json.accessors.get(index).filter(|a| a.component_type == kind)?;
        let start = json.buffer_views.get(a.buffer_view)?.byte_offset.checked_add(a.byte_offset)?;
        let end = start.checked_add(a.count.checked_mul(4 * each)?)?;
        Some(body.get(start..end)?.as_chunks::<4>().0.to_vec())
    };
    let (mut points, mut out) = (Vec::new(), Vec::new());
    let mut known: HashMap<usize, usize> = HashMap::new();
    for p in json.meshes.iter().flat_map(|m| &m.primitives) {
        let base = match known.get(&p.attributes.position) {
            Some(base) => *base,
            None => {
                let base = points.len();
                let read = words(p.attributes.position, FLOAT, 3)?;
                points.extend(read.chunks(3).map(|c| DVec3::from_array([0, 1, 2].map(|i| f64::from(f32::from_le_bytes(c[i]))))));
                known.insert(p.attributes.position, base);
                base
            }
        };
        let read = words(p.indices, UINT, 1)?;
        out.extend(read.as_chunks::<3>().0.iter().map(|t| t.map(|i| base + u32::from_le_bytes(i) as usize)));
    }
    let sound = points.iter().all(|p| p.is_finite()) && out.iter().flatten().all(|i| *i < points.len());
    (sound && !out.is_empty()).then_some((points, out))
}

impl Shape {
    /// `unit_mm` : une unité du fichier, comme `Scenery::unit_mm`.
    pub fn read(glb: &[u8], unit_mm: f64) -> Result<Self, String> {
        let (mut points, triangles) = triangles(glb).ok_or("modèle 3D illisible")?;
        if !(unit_mm.is_finite() && unit_mm > 0.0) {
            return Err("unité du modèle 3D hors domaine".into());
        }
        points.iter_mut().for_each(|p| *p *= unit_mm / 1000.0);
        let (faces, dropped) = Face::of(&points, &triangles);
        Ok(Self { points, triangles, faces, dropped })
    }

    pub(crate) fn dropped(&self) -> usize {
        self.dropped
    }

    pub(crate) fn to_room(&self, s: &Scenery) -> DAffine3 {
        let [rx, ry] = s.tilt_deg.map(f64::to_radians);
        let upright = DMat3::from_rotation_z(FRAC_PI_2) * DMat3::from_rotation_y(ry) * DMat3::from_rotation_x(rx);
        let turned = self.points.iter().map(|p| upright * *p);
        let (low, high) = turned.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), p| (l.min(p), h.max(p)));
        let foot = DVec3::new((low.x + high.x) / 2.0, (low.y + high.y) / 2.0, low.z);
        let turn = DMat3::from_rotation_z(s.azimuth_deg.to_radians());
        DAffine3::from_mat3_translation(turn * upright, DVec3::new(s.x, s.y, s.z) - turn * foot)
    }

    /// Ses faces, dans la salle.
    pub(crate) fn placed(&self, s: &Scenery) -> Vec<Face> {
        let to_room = self.to_room(s);
        let mut faces: Vec<Face> = self.faces.iter().map(|f| f.moved(&to_room)).collect();
        // Une enveloppe renvoie aussi le son à l'intérieur.
        if s.wall_mm.is_some() {
            faces.iter_mut().for_each(|f| f.open = Open::Both);
        }
        faces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Les valeurs viennent de `placeScenery`, sur le même modèle : le dessin et le calcul
    /// doivent le voir au même endroit.
    #[test]
    fn an_object_is_heard_where_it_is_drawn() {
        let points = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [0.0, 3.0, 0.0], [0.0, 0.0, 1.0]].map(DVec3::from_array).to_vec();
        let shape = Shape { points: points.clone(), triangles: Vec::new(), faces: Vec::new(), dropped: 0 };
        let placed: Scenery = serde_json::from_value(serde_json::json!({
            "id": "m", "name": "m", "file": "", "unitMm": 1.0, "tiltDeg": [90.0, 20.0],
            "x": 7.0, "y": -2.0, "z": 1.0, "azimuthDeg": 30.0, "opacity": 1.0
        }))
        .unwrap();
        let drawn = [
            [7.506680, -3.877595, 2.368081],
            [5.627295, -0.622405, 1.000000],
            [6.993650, -2.989001, 5.187158],
            [8.372705, -3.377595, 2.368081],
        ];
        let room = shape.to_room(&placed);
        for (p, known) in points.iter().zip(drawn) {
            assert!((room.transform_point3(*p) - DVec3::from_array(known)).length() < 1e-5);
        }
    }

    #[test]
    fn a_damaged_model_is_refused() {
        for bytes in [&b""[..], b"glTF", &[0xFF; 64]] {
            assert!(Shape::read(bytes, 1000.0).is_err());
        }
    }
}
