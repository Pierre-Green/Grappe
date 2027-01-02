//! Les formes des modèles 3D du projet, gardées d'un calcul à l'autre : en trouver les faces
//! prend plus longtemps que le calcul lui-même.

use crate::equipment;
use grappe_core::scene::Scene;
use grappe_core::shape::{Shape, ShapeLibrary};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::AppHandle;

/// Empreinte du fichier, et son unité au bit près.
type ShapeKey = (String, u64);

#[derive(Default)]
pub struct ShapeCache(Mutex<HashMap<ShapeKey, Arc<Shape>>>);

impl ShapeCache {
    /// Celles que le calcul lit. Les autres sont oubliées.
    pub fn load(&self, app: &AppHandle, scene: &Scene) -> Result<ShapeLibrary, String> {
        let mut out = ShapeLibrary::default();
        let mut cache = self.0.lock().map_err(|e| e.to_string())?;
        let mut used = HashMap::new();
        for s in scene.scenery.iter().filter(|s| s.counts()) {
            let key = (s.file.clone(), s.unit_mm.to_bits());
            let read = || -> Result<_, String> {
                let bytes = equipment::get(app, &s.file)?.ok_or("ce fichier n'est plus dans le projet")?;
                Shape::read(&bytes, s.unit_mm).map(Arc::new)
            };
            let known = used.get(&key).cloned().or_else(|| cache.remove(&key));
            match known.map_or_else(read, Ok) {
                Ok(shape) => {
                    used.insert(key, shape.clone());
                    out.shapes.insert(s.id.clone(), shape);
                }
                Err(e) => out.problems.push(format!("{} : {e}.", s.name)),
            }
        }
        *cache = used;
        Ok(out)
    }
}
