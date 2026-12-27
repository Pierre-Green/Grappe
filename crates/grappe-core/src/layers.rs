//! Les calques d'un projet : l'ordre de la liste, les groupes, et ce qui est masqué ou
//! verrouillé. Un groupe coupé de l'acoustique coupe tout ce qu'il contient, sans toucher
//! à l'état propre de chaque objet : le remettre les retrouve comme avant.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Un objet de la scène, désigné par son id, ou un groupe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    pub id: String,
    /// Affichage seulement : un objet masqué compte toujours dans le calcul.
    #[serde(default)]
    pub hidden: bool,
    /// Ne se choisit, ne se déplace et ne se retire plus.
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub group: Option<LayerGroup>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerGroup {
    pub name: String,
    /// `false` : son contenu ne compte plus dans l'acoustique.
    pub enabled: bool,
    #[serde(default)]
    pub collapsed: bool,
    pub layers: Vec<Layer>,
}

/// Les ids de tout ce qu'un groupe coupe de l'acoustique.
pub fn muted(layers: &[Layer]) -> HashSet<&str> {
    fn walk<'a>(layers: &'a [Layer], off: bool, out: &mut HashSet<&'a str>) {
        for layer in layers {
            if off {
                out.insert(&layer.id);
            }
            if let Some(g) = &layer.group {
                walk(&g.layers, off || !g.enabled, out);
            }
        }
    }
    let mut out = HashSet::new();
    walk(layers, false, &mut out);
    out
}
