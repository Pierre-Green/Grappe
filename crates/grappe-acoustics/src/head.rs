//! Une tête simplifiée, sphère rigide : le témoin auquel comparer la tête mesurée (`hrtf`). Le son arrive plus tôt et plus clair du côté de la source
//! (Brown et Duda, 1998). Une source en face reste intacte. Rien ne distingue l'avant de
//! l'arrière, ni le haut du bas.

use realfft::num_complex::Complex;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Rayon de la tête, m.
const RADIUS_M: f64 = 0.0875;

/// Trajet en plus jusqu'à une oreille, compté depuis le centre et en rayons (Woodworth).
/// `cos` : cosinus de l'angle entre la source et l'axe de cette oreille.
pub(crate) fn path(cos: f64) -> f64 {
    let angle = cos.clamp(-1.0, 1.0).acos();
    if angle < FRAC_PI_2 { -cos } else { angle - FRAC_PI_2 }
}

/// Effet sur une oreille d'un son qui arrive à l'angle dont `cos` est le cosinus, compté
/// depuis l'axe de cette oreille : avance ou retard, et ombre dans l'aigu.
pub(crate) fn ear(cos: f64, f: f64, speed: f64) -> Complex<f64> {
    let shadow = |angle: f64| {
        let alpha = 1.05 + 0.95 * (angle / 150f64.to_radians() * PI).cos();
        let w = TAU * f * RADIUS_M / (2.0 * speed);
        Complex::new(1.0, alpha * w) / Complex::new(1.0, w)
    };
    let angle = cos.clamp(-1.0, 1.0).acos();
    shadow(angle) / shadow(FRAC_PI_2) * Complex::from_polar(1.0, -TAU * f * path(cos) * RADIUS_M / speed)
}
