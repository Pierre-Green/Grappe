//! Des ballons fabriqués pour les tests, comme l'application les fabrique.
#![allow(dead_code)]

use glam::DVec3;
use grappe_acoustics::balloons::generate::Recipe;
use grappe_acoustics::source::Pattern;
use grappe_acoustics::{Balloons, Directivity, Measured};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

pub fn made(recipe: &Recipe) -> Balloons {
    Balloons { imported: None, made: Arc::new(Directivity::read(&recipe.grain().unwrap()).unwrap()) }
}

/// L'origine du ballon est ici le centre de la face avant.
pub fn recipe<'a>(pattern: Pattern, band_hz: Option<[f64; 2]>, measured: Option<&'a Measured>) -> Recipe<'a> {
    Recipe { id: "essai", name: "Essai", pattern, band_hz, front: DVec3::ZERO, measured, low: None, axis: None, synthetic: false }
}

/// Le ballon d'une fiche sans bande ni relevé, fabriqué une fois par exécution.
pub fn balloons(pattern: Pattern) -> &'static Balloons {
    static KNOWN: OnceLock<Mutex<HashMap<String, &'static Balloons>>> = OnceLock::new();
    let mut known = KNOWN.get_or_init(Default::default).lock().unwrap();
    known.entry(format!("{pattern:?}")).or_insert_with(|| Box::leak(Box::new(made(&recipe(pattern, None, None)))))
}
