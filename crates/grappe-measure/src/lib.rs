//! Mesurer une enceinte : jouer un sweep, en tirer la réponse, position par position.
//!
//! - `sweep` : le signal, et comment remonter à la réponse impulsionnelle ;
//! - `impulse` : ce qu'on garde d'une prise, puis son spectre une fois fenêtré ;
//! - `plan` : les positions d'un ballon ou d'une coupe, dans l'ordre où les faire ;
//! - `store` : le dossier d'une prise en cours, qui survit à une coupure ;
//! - `bench` : ce que doit savoir faire un banc motorisé, et un banc simulé.
//!
//! Le son lui-même passe par `src-tauri` : ici, que du calcul et des fichiers.

pub mod bench;
pub mod impulse;
pub mod plan;
pub mod store;
pub mod sweep;

/// À 20 °C, m/s.
pub const SPEED_OF_SOUND: f64 = 343.2;
