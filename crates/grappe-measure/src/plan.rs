//! Les positions à mesurer, dans l'ordre où un banc les fait.
//!
//! Elles suivent des rayons partant de l'axe : c'est la grille que lisent le
//! ballon et la prédiction. Un banc à deux axes atteint chacune par un angle
//! horizontal et un vertical (`Mic::angles`), quelle que soit sa mécanique.

use grappe_loudspeaker::{Mic, Symmetry};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Coverage {
    /// Une seule position : la forme vient de la fiche.
    Axis,
    Horizontal,
    Vertical,
    /// Les deux coupes.
    Cuts,
    Balloon,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub coverage: Coverage,
    pub symmetry: Symmetry,
    pub step_deg: f64,
    /// Jusqu'où s'écarter de l'axe, 180 pour aller derrière.
    pub widest_deg: f64,
    pub distance_m: f64,
}

impl Plan {
    pub fn mics(&self) -> Result<Vec<Mic>, String> {
        let whole = |v: f64| (v - v.round()).abs() < 1e-9;
        if !(self.step_deg >= 1.0 && whole(90.0 / self.step_deg)) {
            return Err("le pas doit tenir un nombre entier de fois dans 90°, et faire au moins 1°".into());
        }
        if !(self.widest_deg >= self.step_deg && self.widest_deg <= 180.0) {
            return Err("l'écart maximal va d'un pas à 180°".into());
        }
        let (sides, heights) = match self.symmetry {
            Symmetry::None => (false, false),
            Symmetry::LeftRight => (true, false),
            Symmetry::TopBottom => (false, true),
            Symmetry::Quarter => (true, true),
        };
        let horizontal: &[f64] = if sides { &[0.0] } else { &[0.0, 180.0] };
        let vertical: &[f64] = if heights { &[90.0] } else { &[90.0, 270.0] };
        let rolls: Vec<f64> = match self.coverage {
            Coverage::Axis => Vec::new(),
            Coverage::Horizontal => horizontal.to_vec(),
            Coverage::Vertical => vertical.to_vec(),
            Coverage::Cuts => [horizontal, vertical].concat(),
            Coverage::Balloon => {
                let count = (360.0 / self.step_deg).round() as usize;
                let all = (0..count).map(|i| i as f64 * self.step_deg);
                let kept = |r: &f64| !(sides && *r > 90.0 && *r < 270.0) && !(heights && *r > 180.0);
                all.filter(kept).collect()
            }
        };
        let steps = (self.widest_deg / self.step_deg + 1e-9).floor() as usize;
        let at = |i: usize, roll: f64| Mic::new(i as f64 * self.step_deg, roll, self.distance_m);
        let mut mics = vec![at(0, 0.0)];
        let behind = steps as f64 * self.step_deg >= 180.0;
        let last = if behind { steps - 1 } else { steps };
        for (k, roll) in rolls.iter().enumerate() {
            // Aller puis retour : le banc ne revient jamais à vide.
            let mut ray: Vec<Mic> = (1..=last).map(|i| at(i, *roll)).collect();
            if k % 2 == 1 {
                ray.reverse();
            }
            mics.extend(ray);
            if k == 0 && behind {
                mics.push(at(steps, 0.0));
            }
        }
        if !mics.iter().all(Mic::check) {
            return Err("distance hors domaine".into());
        }
        Ok(mics)
    }
}
