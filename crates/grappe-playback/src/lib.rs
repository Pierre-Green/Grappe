//! Jouer un morceau en boucle, tel quel ou à travers les réponses d'une place.
//!
//! - `reader` : lit le morceau à la fréquence de la carte son ;
//! - `room` : les réponses d'une place, prêtes pour la convolution ;
//! - `limiter` : rien ne sort trop fort ;
//! - `engine` : assemble le tout, bloc par bloc.
//!
//! Ce crate ne connaît ni la carte son, ni l'acoustique : il reçoit des échantillons et
//! des réponses, et rend des échantillons. Il ne tourne pas dans le fil de la carte son :
//! il peut allouer.

pub mod engine;
pub mod limiter;
pub mod reader;
pub mod room;

pub use engine::{Engine, Mix};
pub use reader::Track;
pub use room::Room;

/// Échantillons calculés d'un coup.
pub const BLOCK: usize = 512;
/// Un échantillon pour chaque oreille, gauche puis droite.
pub type Frame = [f32; 2];

pub(crate) fn from_db(db: f64) -> f32 {
    10f64.powf(db / 20.0) as f32
}
