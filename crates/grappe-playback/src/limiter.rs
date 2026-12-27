//! Dernier maillon avant la carte son : rien ne sort au-dessus de `CEILING`.
//!
//! Il regarde 5 ms en avance et baisse le gain avant la crête, au lieu de la couper net :
//! une crête coupée est un signal carré, dangereux pour les aigus. Les deux oreilles
//! baissent ensemble, sans quoi l'image bougerait.

use crate::Frame;

/// −3 dBFS.
pub const CEILING: f32 = 0.7;
const AHEAD_S: f64 = 0.005;
const RELEASE_S: f64 = 0.2;

pub struct Limiter {
    held: Vec<Frame>,
    needed: Vec<f32>,
    gains: Vec<f32>,
    /// Minimum de `needed` et somme de `gains`, tenus à jour : tout relire à chaque
    /// échantillon coûterait cent fois plus.
    least: f32,
    sum: f64,
    at: usize,
    gain: f32,
    release: f32,
}

impl Limiter {
    pub fn new(sample_rate_hz: u32) -> Self {
        let rate = f64::from(sample_rate_hz);
        let ahead = (AHEAD_S * rate).round() as usize;
        Self {
            held: vec![[0.0; 2]; ahead],
            needed: vec![1.0; ahead],
            gains: vec![1.0; ahead],
            least: 1.0,
            sum: ahead as f64,
            at: 0,
            gain: 1.0,
            release: (1.0 - (-1.0 / (RELEASE_S * rate)).exp()) as f32,
        }
    }

    /// Il baisse le son en ce moment.
    pub fn is_working(&self) -> bool {
        self.least < 1.0
    }

    pub fn next(&mut self, frame: Frame) -> Frame {
        // Une valeur impossible devient du silence.
        let frame = frame.map(|v| if v.is_finite() { v } else { 0.0 });
        let most = frame[0].abs().max(frame[1].abs()).max(1e-9);
        self.held[self.at] = frame;
        let gone = std::mem::replace(&mut self.needed[self.at], (CEILING / most).min(1.0));
        let need = self.needed[self.at];
        if need <= self.least {
            self.least = need;
        } else if gone == self.least && gone < 1.0 {
            self.least = self.needed.iter().copied().fold(1.0, f32::min);
        }
        self.gain = self.least.min(self.gain + (1.0 - self.gain) * self.release);
        self.sum += f64::from(self.gain) - f64::from(std::mem::replace(&mut self.gains[self.at], self.gain));
        self.at = (self.at + 1) % self.held.len();
        // La plus ancienne : tous les gains moyennés la comptaient déjà.
        let gain = (self.sum / self.held.len() as f64) as f32;
        self.held[self.at].map(|v| (v * gain).clamp(-CEILING, CEILING))
    }
}
