//! Les attaches : ce qu'une pièce présente en haut et en bas.
//!
//! Deux pièces se montent si l'attache du bas de l'une est celle du haut de
//! l'autre. Les pièces restent ainsi indépendantes les unes des autres : un
//! adaptateur a une attache différente de chaque côté, et relie deux systèmes
//! qui ne se connaissent pas. L'attache dit ce qui s'emboîte ; chaque pièce garde
//! ses propres limites.

use serde::{Deserialize, Serialize};

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachments {
    /// Nom de l'attache : « SA303 », « K2 »… `None` : rien ne se monte de ce côté.
    pub top: Option<String>,
    pub bottom: Option<String>,
    #[serde(default = "yes")]
    pub flown: bool,
    #[serde(default = "yes")]
    pub stacked: bool,
    /// Nombre d'enceintes que cette pièce peut porter sous elle en vol. `None` :
    /// la pièce n'en dit rien, seul le calcul des charges limite.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_speakers_below: Option<usize>,
}

impl Attachments {
    /// `lower` se monte-t-elle directement sous celle-ci ?
    pub fn accept_below(&self, lower: &Self, flown: bool) -> bool {
        let allowed = |a: &Self| if flown { a.flown } else { a.stacked };
        self.bottom.is_some() && self.bottom == lower.top && allowed(self) && allowed(lower)
    }

    /// `speakers` : le nombre d'enceintes sous cette pièce, en vol.
    pub fn carry(&self, speakers: usize) -> bool {
        self.max_speakers_below.is_none_or(|max| speakers <= max)
    }
}

/// Une pièce qui relie deux attaches différentes. Le format la prévoit ; aucun
/// calcul de charge ne la traite encore, et une grappe ne peut donc pas en contenir.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterModel {
    pub id: String,
    pub name: String,
    pub mass_kg: f64,
    pub attachments: Attachments,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(top: &str, bottom: &str) -> Attachments {
        let side = |s: &str| (!s.is_empty()).then(|| s.to_string());
        Attachments { top: side(top), bottom: side(bottom), flown: true, stacked: true, max_speakers_below: None }
    }

    #[test]
    fn an_adapter_links_two_systems_that_do_not_know_each_other() {
        let (big, small) = (part("K2", "K2"), part("Kara", "Kara"));
        let adapter = Attachments { stacked: false, max_speakers_below: Some(6), ..part("K2", "Kara") };
        assert!(!big.accept_below(&small, true));
        assert!(big.accept_below(&adapter, true) && adapter.accept_below(&small, true));
        assert!(!adapter.accept_below(&big, true));
        // Ses limites sont les siennes.
        assert!(!adapter.accept_below(&small, false));
        assert!(adapter.carry(6) && !adapter.carry(7));
    }

    #[test]
    fn a_side_without_attachment_takes_nothing() {
        assert!(!part("A", "").accept_below(&part("", "A"), true));
    }
}
