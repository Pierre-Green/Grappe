//! Les montages de subs : un module directif, répété en rangée. De ses quelques cotes
//! viennent la place, le retard, le gain et la polarité de chaque caisse.
//!
//! Repère du montage : `ahead` vers le public, `left` vers la gauche vue de la scène. Son
//! origine est la caisse avant du milieu de la rangée ; tout le reste est à côté ou
//! derrière.

use serde::{Deserialize, Serialize};

const MAX_BOXES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SubModule {
    Single,
    /// Caisses l'une derrière l'autre, retardées pour s'ajouter vers l'avant.
    Endfire,
    /// Deux caisses, celle de derrière inversée et retardée pour annuler vers l'arrière.
    Gradient,
    /// Une pile dont une caisse sur trois est retournée, inversée et retardée.
    Flipped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RowShape {
    Line,
    /// Les caisses sont posées et tournées sur un arc.
    Arc,
    /// Elles restent en ligne : des retards font l'arc.
    VirtualArc,
}

/// Les cotes qu'un module ou une rangée n'utilise pas sont gardées, sans effet.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubSetup {
    pub module: SubModule,
    /// Caisses d'un endfire ou d'une pile retournée.
    pub depth_count: usize,
    /// Entre deux caisses d'un endfire ou d'un gradient, m.
    pub depth_spacing_m: f64,
    /// Baisse les caisses de face d'une pile retournée pour que l'arrière s'annule.
    pub balanced: bool,
    pub shape: RowShape,
    /// Modules dans la rangée.
    pub count: usize,
    /// Entre deux modules voisins, m.
    pub spacing_m: f64,
    /// Ouverture de l'arc, d'un bout à l'autre, degrés.
    pub angle_deg: f64,
}

/// Une caisse du montage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SubPlace {
    pub ahead_m: f64,
    pub left_m: f64,
    /// Rang dans la pile, 0 au sol.
    pub level: usize,
    /// Orientation par rapport au montage, degrés, positive vers la gauche.
    pub turn_deg: f64,
    pub reversed: bool,
    pub delay_s: f64,
    pub gain_db: f64,
    pub inverted: bool,
}

const FRONT: SubPlace = SubPlace {
    ahead_m: 0.0, left_m: 0.0, level: 0, turn_deg: 0.0, reversed: false, delay_s: 0.0, gain_db: 0.0, inverted: false,
};

/// Au centimètre du dessus : suivre le conseil doit suffire.
fn meters(v: f64) -> String {
    format!("{:.2}", (v * 100.0 - 1e-6).ceil() / 100.0).replace('.', ",")
}

impl SubSetup {
    fn check(&self) -> Result<(), String> {
        let spacing = 0.1..=20.0;
        let ok = (2..=8).contains(&self.depth_count)
            && (1..=MAX_BOXES).contains(&self.count)
            && spacing.contains(&self.depth_spacing_m)
            && spacing.contains(&self.spacing_m)
            && (0.0..=180.0).contains(&self.angle_deg);
        if !ok {
            return Err("montage de subs hors domaine : 2 à 8 caisses par module, espacements 0,1 à 20 m, arc 0 à 180°".into());
        }
        let boxes = self.module(0.0, 1.0).len() * self.count;
        (boxes <= MAX_BOXES).then_some(()).ok_or_else(|| format!("montage de {boxes} subs : {MAX_BOXES} au plus"))
    }

    /// Un module, de l'avant vers l'arrière ou du sol vers le haut.
    fn module(&self, turned_m: f64, speed: f64) -> Vec<SubPlace> {
        let late = self.depth_spacing_m / speed;
        match self.module {
            SubModule::Single => vec![FRONT],
            SubModule::Endfire => (0..self.depth_count)
                .map(|i| SubPlace {
                    ahead_m: -self.depth_spacing_m * i as f64,
                    delay_s: late * (self.depth_count - 1 - i) as f64,
                    ..FRONT
                })
                .collect(),
            SubModule::Gradient => {
                vec![FRONT, SubPlace { ahead_m: -self.depth_spacing_m, delay_s: late, inverted: true, ..FRONT }]
            }
            SubModule::Flipped => {
                let reversed = ((self.depth_count as f64 / 3.0).round() as usize).max(1);
                let facing = self.depth_count - reversed;
                // Au milieu de la pile : les deux groupes ont le même centre, ou presque.
                let first = facing / 2;
                let balance = if self.balanced { 20.0 * (reversed as f64 / facing as f64).log10() } else { 0.0 };
                (0..self.depth_count)
                    .map(|level| match (first..first + reversed).contains(&level) {
                        true => SubPlace { level, reversed: true, delay_s: turned_m / speed, inverted: true, ..FRONT },
                        false => SubPlace { level, gain_db: balance, ..FRONT },
                    })
                    .collect()
            }
        }
    }

    fn step_rad(&self) -> f64 {
        self.angle_deg.to_radians() / (self.count.max(2) - 1) as f64
    }

    /// Où est chaque module : la caisse avant de chacun, de gauche à droite.
    fn row(&self, speed: f64) -> Vec<SubPlace> {
        let middle = (self.count - 1) as f64 / 2.0;
        let bent = self.count > 1 && self.angle_deg > 0.0;
        // Sagitte d'un arc dont la corde est la rangée.
        let half = self.spacing_m * middle;
        let chord_radius = half / (self.angle_deg.to_radians() / 2.0).sin();
        let behind = |left: f64| chord_radius - (chord_radius * chord_radius - left * left).max(0.0).sqrt();
        let nearest = if self.count % 2 == 0 { self.spacing_m / 2.0 } else { 0.0 };
        (0..self.count)
            .map(|i| {
                let from_middle = middle - i as f64;
                let left_m = self.spacing_m * from_middle;
                match self.shape {
                    RowShape::Arc if bent => {
                        let turn = self.step_rad() * from_middle;
                        let radius = self.spacing_m / self.step_rad();
                        SubPlace {
                            ahead_m: radius * (turn.cos() - 1.0),
                            left_m: radius * turn.sin(),
                            turn_deg: turn.to_degrees(),
                            ..FRONT
                        }
                    }
                    RowShape::VirtualArc if bent => {
                        SubPlace { left_m, delay_s: (behind(left_m) - behind(nearest)) / speed, ..FRONT }
                    }
                    _ => SubPlace { left_m, ..FRONT },
                }
            })
            .collect()
    }

    /// Chaque caisse, module par module. `turned_m` : ce dont recule le haut-parleur d'une
    /// caisse qu'on retourne sur place.
    pub fn places(&self, turned_m: f64, speed: f64) -> Result<Vec<SubPlace>, String> {
        self.check()?;
        let module = self.module(turned_m, speed);
        let put = |at: SubPlace| {
            let (sin, cos) = at.turn_deg.to_radians().sin_cos();
            module.iter().map(move |own| SubPlace {
                ahead_m: at.ahead_m + own.ahead_m * cos,
                left_m: at.left_m + own.ahead_m * sin,
                turn_deg: at.turn_deg,
                delay_s: at.delay_s + own.delay_s,
                ..*own
            })
        };
        Ok(self.row(speed).into_iter().flat_map(put).collect())
    }

    /// Des caisses de ces dimensions qui se toucheraient, s'il y en a.
    pub fn overlap(&self, width_m: f64, depth_m: f64) -> Option<String> {
        let deep = matches!(self.module, SubModule::Endfire | SubModule::Gradient);
        if deep && self.depth_spacing_m < depth_m - 1e-6 {
            return Some(format!("Les caisses se chevauchent en profondeur : il faut au moins {} m.", meters(depth_m)));
        }
        if self.count < 2 {
            return None;
        }
        let mut free = self.spacing_m;
        if self.shape == RowShape::Arc && self.angle_deg > 0.0 {
            // Sur un arc, ce sont les coins arrière de la dernière caisse qui se touchent.
            let last = self.module(0.0, 1.0).iter().map(|p| -p.ahead_m).fold(0.0, f64::max);
            let rear = self.spacing_m / self.step_rad() - last - depth_m / 2.0;
            free = 2.0 * rear * (self.step_rad() / 2.0).tan();
        }
        (free < width_m - 1e-6).then(|| format!("Les modules se chevauchent : écarte-les d'au moins {} m de plus.", meters(width_m - free)))
    }
}
