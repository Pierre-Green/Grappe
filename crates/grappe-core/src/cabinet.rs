//! Domaine « enceinte posée » : sub ou point source, décrit par sa fiche.
//!
//! À part de `speaker`, dont les modèles s'assemblent en grappe et portent tout
//! le perçage dont la statique a besoin. Une enceinte posée n'a ni charnière ni
//! couronne : lui donner le même modèle obligerait à inventer ces cotes, ou à
//! les rendre facultatives partout où le rigging compte dessus.

use grappe_acoustics::sheet::CabinetKind;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CabinetModel {
    pub id: String,
    pub name: String,
    /// Marque, pour ranger la bibliothèque. Vide : sans marque.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub brand: String,
    pub kind: CabinetKind,
    /// Dimensions hors tout, mm.
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    pub mass_kg: f64,
    /// Bande utile, Hz : filtres du 4e ordre à ces deux fréquences (−6 dB).
    pub band_hz: [f64; 2],
    /// Ouvertures nominales à −6 dB, degrés. Sans effet pour un sub.
    pub coverage_horizontal_deg: f64,
    pub coverage_vertical_deg: f64,
}

impl CabinetModel {
    pub fn check(&self) -> Result<(), String> {
        let sized = [self.width, self.height, self.depth]
            .iter()
            .all(|v| (50.0..=5000.0).contains(v));
        let [low, high] = self.band_hz;
        let band = (10.0..=20_000.0).contains(&low) && high <= 24_000.0 && low < high;
        let covered = [self.coverage_horizontal_deg, self.coverage_vertical_deg]
            .iter()
            .all(|v| (5.0..=360.0).contains(v));
        let ok = sized && band && covered && (0.0..=2000.0).contains(&self.mass_kg);
        ok.then_some(()).ok_or_else(|| {
            format!(
                "enceinte « {} » hors domaine : côtés 50 à 5000 mm, masse 0 à 2000 kg, bande croissante de 10 Hz à 24 kHz, ouvertures 5 à 360°",
                self.name
            )
        })
    }
}
