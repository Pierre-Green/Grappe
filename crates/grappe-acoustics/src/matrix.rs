//! Le matriçage : ce que chaque grappe ou enceinte reçoit de chaque canal du programme.
//!
//! C'est une liste de canaux, chacun avec son gain ; un canal absent n'arrive pas (−∞ dB).
//! Aujourd'hui le programme est stéréo. Un canal de plus s'ajoute à `Channel`, et les
//! projets enregistrés avant se lisent toujours.
//!
//! L'écoute s'en sert, et la phase idéale par côté (`scene::Phase`) pour savoir qui joue à
//! gauche ou à droite. Les cartes et l'autofilter supposent le même signal partout.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Channel {
    L,
    R,
}

impl Channel {
    /// Dans l'ordre des voies d'un fichier son.
    pub const ALL: [Channel; 2] = [Channel::L, Channel::R];
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Feed {
    pub channel: Channel,
    pub gain_db: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Matrix(pub Vec<Feed>);

/// Mono : L et R à −6 dB. Un même signal sur les deux en ressort inchangé.
impl Default for Matrix {
    fn default() -> Self {
        Self(Channel::ALL.map(|channel| Feed { channel, gain_db: -6.0 }).to_vec())
    }
}

impl Matrix {
    /// Le canal qu'elle joue presque seul, par son rang dans `Channel::ALL`. `None` : un mélange,
    /// qui n'est d'aucun côté.
    pub fn side(gains: &[f64; Channel::ALL.len()]) -> Option<usize> {
        /// 6 dB de plus que tous les autres.
        const APART: f64 = 2.0;
        (0..gains.len()).find(|&i| gains[i] > 0.0 && gains.iter().enumerate().all(|(k, g)| k == i || gains[i] >= APART * g))
    }

    /// Gain linéaire de chaque canal, dans l'ordre de `Channel::ALL`.
    pub fn gains(&self) -> [f64; Channel::ALL.len()] {
        Channel::ALL.map(|c| self.0.iter().filter(|s| s.channel == c).map(|s| 10f64.powf(s.gain_db / 20.0)).sum())
    }
}
