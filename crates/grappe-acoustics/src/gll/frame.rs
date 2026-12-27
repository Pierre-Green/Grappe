//! Les cadres d'accroche. Le fichier dit où l'enceinte du haut s'y accroche, leur masse, leur
//! centre de gravité et parfois leurs trous de levage. Il ne dit pas leur charge admissible.

use super::drawing::Drawing;
use super::raw::Reader;
use super::{turned, BoxType, Gll};
use glam::DVec3;

/// Un trou de levage est au moins aussi haut au-dessus de l'accroche, m. Plus bas, ce sont les
/// points où l'enceinte se fixe.
const ABOVE_M: f64 = 0.02;

/// Un cadre qui se suspend.
#[derive(Clone, Debug)]
pub struct Frame {
    pub name: String,
    key: String,
    /// `None` : le fichier l'a laissée à zéro.
    pub mass_kg: Option<f64>,
    /// Où tombe l'origine de l'enceinte du haut. Repère du cadre : x avant, y gauche, z haut.
    joint: DVec3,
    cg: Option<DVec3>,
    pickups: Vec<DVec3>,
    /// Les deux coins opposés de son dessin.
    corners: Option<[DVec3; 2]>,
}

/// Un cadre posé sur une enceinte, en mm : origine au centre du dessus de la caisse, x vers
/// l'arrière, y vers le haut.
#[derive(Clone, Debug, PartialEq)]
pub struct Mount {
    /// Vide : le fichier ne les donne pas.
    pub pickups: Vec<[f64; 2]>,
    pub cg: Option<[f64; 2]>,
    pub size: Option<FrameSize>,
}

/// L'encombrement dessiné d'un cadre posé, mm, dans le même repère.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameSize {
    pub front: f64,
    pub rear: f64,
    pub top: f64,
    pub width: f64,
}

impl Frame {
    /// `None` : un support au sol, ou l'absence de cadre, qui s'écrit aussi comme un cadre.
    pub(super) fn read(mut f: Reader) -> Result<Option<Self>, String> {
        let name = f.text()?;
        let hangs = f.u32()? == 1;
        // Absent, il n'est fait que de points confondus.
        let drawing = f.chunk().and_then(Drawing::read).ok().and_then(|d| d.corners().ok());
        let mut point = || Ok::<_, String>(turned([f.f64()?, f.f64()?, f.f64()?]));
        let (joint, cg) = (point()?, point()?);
        let mass_kg = f.f64()?;
        let mut pickups = f.list()?.into_iter().map(|mut p| {
            p.text()?;
            Ok(turned([p.f64()?, p.f64()?, p.f64()?]))
        }).collect::<Result<Vec<_>, String>>()?;
        let key = f.text()?;
        if !joint.is_finite() || !cg.is_finite() || !pickups.iter().all(|p| p.is_finite() && p.length() < 10.0) {
            return Err("cadre illisible".into());
        }
        pickups.retain(|p| p.z > joint.z + ABOVE_M);
        // Un seul ne porte pas une grappe : c'est celui du pull-back, ou un point jamais renseigné.
        if pickups.len() < 2 {
            pickups.clear();
        }
        let none = name.to_lowercase().starts_with("no frame");
        Ok((hangs && !none).then_some(Self {
            name, key, joint, pickups,
            mass_kg: Some(mass_kg).filter(|m| *m > 0.0 && *m < 5000.0),
            cg: (cg != DVec3::ZERO).then_some(cg),
            corners: drawing.filter(|[low, high]| low.is_finite() && high.is_finite()),
        }))
    }

    /// `None` : les cotes de l'enceinte sont illisibles.
    pub fn mount(&self, on: &BoxType) -> Option<Mount> {
        let [low, high] = on.corners?;
        let place = |p: DVec3| {
            let p = p - self.joint;
            [((low.x + high.x) / 2.0 - p.x) * 1000.0, (p.z - high.z) * 1000.0]
        };
        Some(Mount {
            pickups: self.pickups.iter().map(|p| place(*p)).collect(),
            cg: self.cg.map(place),
            size: self.corners.map(|[a, b]| {
                let ([rear, _], [front, top]) = (place(a), place(b));
                FrameSize { front, rear, top, width: (b.y - a.y) * 1000.0 }
            }),
        })
    }
}

impl Gll {
    /// Cette enceinte se suspend-elle à ce cadre ?
    pub fn carries(&self, frame: &Frame, one: &BoxType) -> bool {
        self.links.iter().any(|l| l.upper == frame.key && l.lower == one.detail)
    }
}
