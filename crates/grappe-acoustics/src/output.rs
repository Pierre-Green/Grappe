//! Ce qu'on a pour écouter, et ce que ça change : comment le son d'une direction se
//! répartit entre la sortie gauche et la droite.
//!
//! - **Casque ou écouteurs** : chaque sortie va droit dans une oreille. C'est donc au
//!   calcul de faire ce que ferait la tête : retard, ombre et couleur de chaque côté (`hrtf`).
//! - **Haut-parleurs** : la tête de l'auditeur est déjà là, une seconde fausserait tout. Le
//!   son se place entre les deux enceintes par son seul niveau. Ce qui vient de plus loin
//!   que l'une d'elles y reste collé, et l'arrière se replie devant.
//!
//! Une direction est donnée dans le repère de la tête : `x` devant, `y` à gauche, `z` en haut.

use super::{head, hrtf};
use glam::DVec3;
use realfft::num_complex::Complex;
use serde::{Deserialize, Serialize};

/// Angle des deux haut-parleurs d'une écoute stéréo ordinaire, de part et d'autre de l'axe.
const SPEAKER_DEG: f64 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Output {
    /// Casque, à travers la tête mesurée.
    Headphones,
    /// Casque, à travers la sphère d'avant, pour comparer. Au même niveau que l'autre.
    Sphere,
    Speakers,
}

/// Ce que les deux sorties reçoivent d'une direction.
pub(crate) enum Pair {
    Measured([hrtf::Ear; 2]),
    /// Cosinus vers la gauche, et célérité.
    Sphere(f64, f64),
    Panned([f64; 2]),
}

impl Output {
    pub(crate) fn toward(self, toward: DVec3, speed: f64) -> Pair {
        match self {
            Output::Headphones => Pair::Measured(hrtf::ku100().ears(toward, speed)),
            Output::Sphere => Pair::Sphere(toward.y, speed),
            Output::Speakers => Pair::Panned(pan(toward.y)),
        }
    }
}

impl Pair {
    /// Gains de la sortie gauche puis de la droite.
    pub(crate) fn gains(&self, f: f64) -> [Complex<f64>; 2] {
        match self {
            Pair::Measured([left, right]) => [left.gain(f), right.gain(f)],
            Pair::Sphere(left, speed) => [*left, -left].map(|cos| head::ear(cos, f, *speed)),
            Pair::Panned(gains) => gains.map(|gain| Complex::new(gain, 0.0)),
        }
    }
}

/// Loi des tangentes, à puissance constante. `side` : sinus de l'angle vers la gauche.
fn pan(side: f64) -> [f64; 2] {
    let most = SPEAKER_DEG.to_radians();
    let angle = side.clamp(-1.0, 1.0).asin().clamp(-most, most);
    let lean = angle.tan() / most.tan();
    let power = (1.0 + lean * lean).sqrt();
    [(1.0 + lean) / power, (1.0 - lean) / power]
}
