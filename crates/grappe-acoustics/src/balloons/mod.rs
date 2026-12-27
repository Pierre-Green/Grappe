//! Les ballons d'un `.grain` : la somme complexe de sources décrites par des ballons
//! mesurés. La commande `grappe predict` s'en sert en absolu (`field`), les cartes de
//! l'application en relatif (`directivity`). Conventions : `docs/conventions.md` (`e^(+jωt)`, X avant, Y gauche,
//! Z haut, SI).
//!
//! - `balloon` : un ballon ramené à sa source, et son interpolation ;
//! - `filter` : la réponse complexe d'un filtre ou d'un passif ;
//! - `loudspeaker` : les sources d'une variante d'un `.grain` ;
//! - `directivity` : le rayonnement relatif d'une enceinte, pour les cartes ;
//! - `generate` : le ballon d'une enceinte d'après sa fiche et ses relevés ;
//! - `field` : la pression de sources posées, en des points ;
//! - `virtual_mic` : des ballons calculés, pour les tests et les exemples.
//!
//! **Ce que le calcul ne fait pas** : ni réflexion, ni masquage, ni effet des voisines.
//! Une donnée inconnue donne un résultat inconnu, jamais zéro.

pub mod balloon;
pub mod directivity;
pub mod field;
pub mod filter;
pub mod generate;
pub mod loudspeaker;
pub mod virtual_mic;

pub use balloon::Balloon;
pub use directivity::Directivity;
pub use field::{Air, Drive, Field, PlacedSource};
pub use super::air::Atmosphere;
pub use loudspeaker::{Loudspeaker, Source};

pub type Complex = num_complex::Complex<f64>;

/// Pression de référence des niveaux, Pa.
pub const REFERENCE_PA: f64 = 20e-6;

pub fn level_db(pressure: Complex) -> f64 {
    20.0 * (pressure.norm() / REFERENCE_PA).log10()
}
