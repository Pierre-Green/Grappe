//! Ce que la grille fait à une onde : à longueur d'onde égale, elle oscille un peu moins vite
//! qu'en vrai, et un peu plus fort.

use std::f64::consts::TAU;

/// Carré du pas de temps, rapporté à la maille. La limite de stabilité est à 3/4.
pub const COURANT_SQ: f64 = 0.74;

/// Directions et poids qui moyennent exactement tout ce qui varie doucement (Lebedev).
fn directions() -> impl Iterator<Item = ([f64; 3], f64)> {
    let axes = (0..3).map(|i| (std::array::from_fn(|j| if i == j { 1.0 } else { 0.0 }), 2.0 / 15.0));
    let r = 1.0 / 3f64.sqrt();
    axes.chain(std::iter::once(([r, r, r], 8.0 * 3.0 / 40.0)))
}

/// Une grille, pour une vitesse du son donnée.
#[derive(Clone, Copy, Debug)]
pub struct Dispersion {
    pub step_m: f64,
    pub dt_s: f64,
    speed: f64,
}

impl Dispersion {
    pub fn new(step_m: f64, speed: f64) -> Self {
        Self { step_m, dt_s: COURANT_SQ.sqrt() * step_m / speed, speed }
    }

    /// Le laplacien de la grille pour une onde de `kh` radians par maille.
    fn symbol(kh: f64) -> f64 {
        directions()
            .map(|(d, w)| {
                let [x, y, z] = d.map(|c| 4.0 * (c * kh / 2.0).sin().powi(2));
                w * (x + y + z - (x * y + y * z + z * x) / 6.0)
            })
            .sum()
    }

    fn kh(&self, hz: f64) -> f64 {
        TAU * hz / self.speed * self.step_m
    }

    /// Radians par pas de temps où la grille place cette fréquence.
    pub fn angle(&self, hz: f64) -> f64 {
        2.0 * (COURANT_SQ * Self::symbol(self.kh(hz)) / 4.0).sqrt().min(1.0).asin()
    }

    /// La vraie fréquence d'une onde qui tourne de `angle` par pas. `None` : trop aiguë pour la
    /// grille.
    pub fn frequency(&self, angle: f64) -> Option<f64> {
        let (mut low, mut high) = (0.0, 2.0 * self.speed / (TAU * self.step_m));
        if angle > self.angle(high) {
            return None;
        }
        for _ in 0..50 {
            let middle = 0.5 * (low + high);
            if self.angle(middle) < angle { low = middle } else { high = middle }
        }
        Some(0.5 * (low + high))
    }

    /// De combien la grille exagère une source ponctuelle.
    pub fn excess(&self, hz: f64) -> f64 {
        let kh = self.kh(hz).max(1e-3);
        let e = 1e-3 * kh;
        2.0 * kh * 2.0 * e / (Self::symbol(kh + e) - Self::symbol(kh - e))
    }

    /// Ce qu'il faut donner à une paroi pour qu'elle absorbe comme prévu, onde rasante.
    pub fn admittance(&self, hz: f64) -> f64 {
        COURANT_SQ.sqrt() * self.kh(hz) / self.angle(hz).sin()
    }
}
