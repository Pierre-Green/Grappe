//! Réglages globaux (brief §6, §9) : coefficients de sécurité/dynamique, mapping
//! d'axes outil pour l'export. Goupilles et tôles sont dans la fiche de l'enceinte.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AxisMapping {
    pub tool_x: String,
    pub tool_y: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub safety_factor: f64,
    pub dynamic_factor: f64,
    pub gravity: f64,
    pub share_per_flank: f64,
    pub axis_mapping: AxisMapping,
    /// Tolérance du pull-back autour de la verticale, en degrés : la direction
    /// doit rester dans 180° ± cette valeur (convention §2, 180° = vers le
    /// haut). 10° par défaut, comme Meyer Sound.
    pub pull_back_tolerance_deg: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            safety_factor: 4.0,
            dynamic_factor: 1.3,
            gravity: 9.80665,
            share_per_flank: 0.5,
            axis_mapping: AxisMapping {
                tool_x: "X".into(),
                tool_y: "-Y".into(),
            },
            pull_back_tolerance_deg: 10.0,
        }
    }
}
