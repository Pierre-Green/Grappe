//! Cinématique de grappe (brief §4) : position, inclinaison et CG global de
//! chaque enceinte une fois la chaîne assemblée, les deux façons de fixer
//! `φ_initial` (pendaison libre, ou assiette de calage en stack).
//!
//! Une grappe est **hétérogène** : chaque position porte son propre modèle
//! d'enceinte (SA303-ISOPHASE, SA303-CCA, renfort de grave, ...), donc sa
//! propre géométrie, masse et CG. Tout le calcul travaille sur une chaîne de
//! `ChainSpeaker` — un bundle dérivé une seule fois par position — au
//! lieu d'une géométrie unique partagée : c'est ce qui évite de trimballer des
//! tableaux parallèles (masses, CG, silhouettes) dans chaque signature.

use crate::speaker::{RearBar, RiggingHardware, SpeakerGeometry, SpeakerMechanicalModel};
use crate::vector::Vec2;
use serde::Serialize;

/// Une enceinte de la chaîne, entièrement dérivée de son `SpeakerMechanicalModel` :
/// géométrie (trous, couronne), masse, CG local et silhouette. Tout ce dont la
/// physique a besoin pour une position donnée, calculé une fois pour toutes.
#[derive(Clone, Debug)]
pub struct ChainSpeaker {
    pub geo: SpeakerGeometry,
    /// Cotation de la barre arrière portée par cette position. Son profil de
    /// largeur est de longueur variable, donc `ChainSpeaker` n'est plus `Copy` :
    /// il se clone là où il était recopié, ce qui ne change rien au sens.
    pub rear_bar: RearBar,
    pub hardware: Option<RiggingHardware>,
    /// Face arrière du caisson, repère enceinte.
    pub rear_face_x: f64,
    pub cg_local: Vec2,
    pub mass_kg: f64,
    pub frame_hole_splay: f64,
    /// Silhouette (trapèze) en repère enceinte — sert au test de collision de
    /// le pull-back et au rendu, sans jamais recalculer la trigonométrie.
    pub outline: [Vec2; 4],
}

impl ChainSpeaker {
    pub fn from_model(m: &SpeakerMechanicalModel) -> Self {
        Self {
            geo: SpeakerGeometry::compute(m),
            rear_bar: m.rear_bar.clone(),
            hardware: m.hardware,
            rear_face_x: m.rear_face_x,
            cg_local: Vec2::new(m.cg[0], m.cg[1]),
            mass_kg: m.mass_kg,
            frame_hole_splay: m.frame_hole_splay,
            outline: crate::speaker::speaker_outline(m),
        }
    }
}

/// Jour en façade entre deux enceintes adjacentes à ce splay : distance entre
/// le coin avant-bas de celle du haut et le coin avant-haut de celle du bas.
///
/// La charnière est en façade mais légèrement en retrait de la face : incliner
/// fait donc bâiller la façade, d'autant plus que l'angle est grand. On mesure
/// ce jour sur deux enceintes réellement assemblées, en réutilisant la
/// cinématique déjà validée plutôt qu'une approximation trigonométrique.
pub fn front_gap_mm(speaker: &SpeakerMechanicalModel, splay_deg: f64) -> f64 {
    let chain = [ChainSpeaker::from_model(speaker), ChainSpeaker::from_model(speaker)];
    let speakers = build_cluster(&chain, &[splay_deg], 0.0);
    let upper = speakers[0];
    let lower = speakers[1];
    // Silhouette en repère enceinte : 0 = coin avant-haut, 3 = coin avant-bas.
    let upper_front_bottom = upper.o + upper.outline[3].rotate(upper.phi);
    let lower_front_top = lower.o + lower.outline[0].rotate(lower.phi);
    (lower_front_top - upper_front_bottom).norm()
}

/// Position, inclinaison et CG global d'une enceinte dans une grappe. Le CG
/// global et la silhouette sont fournis ici (plutôt que recalculés côté front)
/// pour que l'`ArrayViewer` n'ait jamais à faire de rotation lui-même — seule
/// la mise à l'échelle pixels est tolérée en TypeScript (brief §1). La
/// silhouette est par enceinte : dans une grappe hétérogène, deux positions
/// n'ont pas forcément la même.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerInstance {
    pub o: Vec2,
    pub phi: f64,
    pub cg: Vec2,
    /// Silhouette (trapèze) en repère enceinte, à dessiner telle quelle dans
    /// le groupe déjà tourné de cette enceinte.
    pub outline: [Vec2; 4],
}

/// Construit la chaîne d'enceintes (brief §4). `splays_deg` du haut vers le
/// bas, `chain` compte exactement une enceinte de plus.
///
/// La jonction relie les deux caissons par une **bielle** goupillée en deux
/// points : en haut sur le trou avant-bas de l'enceinte du haut, en bas sur le
/// trou avant-haut (`ht`) de celle du dessous. Le partage est égal et imposé
/// par construction — pour un splay `k` la bielle tourne de `k/2` et le
/// caisson du bas de `k/2` de plus — d'où `pv_at(k)` plutôt qu'un point fixe,
/// et deux géométries différentes dans le même pas. Déclarer deux modèles compatibles
/// (`BelowCompatibility`), c'est justement affirmer que ces deux pièces
/// s'assemblent.
pub fn build_cluster(
    chain: &[ChainSpeaker],
    splays_deg: &[f64],
    phi_initial: f64,
) -> Vec<SpeakerInstance> {
    let mut speakers = Vec::with_capacity(chain.len());
    let mut o = Vec2::ZERO;
    let mut phi = phi_initial;
    for (i, speaker) in chain.iter().enumerate() {
        speakers.push(SpeakerInstance {
            o,
            phi,
            cg: o + speaker.cg_local.rotate(phi),
            outline: speaker.outline,
        });
        if i < splays_deg.len() {
            let phi_next = phi + splays_deg[i].to_radians();
            // `pv_at` et non un `pv` figé : la bielle avant s'incline de la
            // moitié du splay, donc la goupille basse — là où atterrit le `ht`
            // du caisson du dessous — se déplace avec lui (brief §2, §7).
            let pv = speaker.geo.pv_at(splays_deg[i]);
            o = (o + pv.rotate(phi)) - chain[i + 1].geo.ht.rotate(phi_next);
            phi = phi_next;
        }
    }
    speakers
}

/// Barycentre pondéré par la masse de chaque enceinte : dans une grappe
/// hétérogène, un renfort de grave ne pèse pas comme une tête, donc jamais une
/// moyenne simple des positions.
pub fn weighted_cg(chain: &[ChainSpeaker], speakers: &[SpeakerInstance]) -> Vec2 {
    let mut total = 0.0;
    let mut sum = Vec2::ZERO;
    for (speaker, instance) in chain.iter().zip(speakers) {
        total += speaker.mass_kg;
        sum = sum + instance.cg * speaker.mass_kg;
    }
    if total == 0.0 {
        return Vec2::ZERO;
    }
    sum * (1.0 / total)
}

/// Masse rigidement liée à l'enceinte du haut : le bumper en vol. Elle tourne
/// avec elle, ne charge aucune jonction ni aucun pion — son poids descend
/// directement à la manille — mais elle déplace le CG de l'ensemble, donc
/// l'assiette en pendaison libre et la charge de manille.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttachedMass {
    pub mass_kg: f64,
    /// CG, repère de l'enceinte du haut.
    pub local: Vec2,
}

/// Masse et CG global de la grappe **plus** la masse liée à l'enceinte du
/// haut, s'il y en a une.
pub fn combined_mass_cg(
    chain: &[ChainSpeaker],
    speakers: &[SpeakerInstance],
    attached: Option<AttachedMass>,
) -> (f64, Vec2) {
    let chain_mass: f64 = chain.iter().map(|c| c.mass_kg).sum();
    let chain_cg = weighted_cg(chain, speakers);
    let Some(a) = attached.filter(|a| a.mass_kg > 0.0) else {
        return (chain_mass, chain_cg);
    };
    let top = speakers[0];
    let a_cg = top.o + a.local.rotate(top.phi);
    let total = chain_mass + a.mass_kg;
    (total, (chain_cg * chain_mass + a_cg * a.mass_kg) * (1.0 / total))
}

/// `φ_initial` en suspension libre : le CG de l'ensemble passe sous le point de levage.
pub fn phi_initial_free_hang(chain: &[ChainSpeaker], splays_deg: &[f64], pickup: Vec2) -> f64 {
    phi_free_hang_with(chain, splays_deg, pickup, None)
}

/// Même chose, avec une masse liée à l'enceinte du haut (le bumper) : c'est
/// le CG de l'ensemble grappe + bumper qui passe sous le point de levage.
pub fn phi_free_hang_with(
    chain: &[ChainSpeaker],
    splays_deg: &[f64],
    pickup: Vec2,
    attached: Option<AttachedMass>,
) -> f64 {
    let speakers = build_cluster(chain, splays_deg, 0.0);
    let (_, cm) = combined_mass_cg(chain, &speakers, attached);
    let d = cm - (speakers[0].o + pickup);
    -(d.x).atan2(-d.y)
}

/// `φ_initial` en stack : fixé par l'angle de l'enceinte du bas.
pub fn phi_initial_stack(bottom_angle_deg: f64, splays_deg: &[f64]) -> f64 {
    let sum_splay_deg: f64 = splays_deg.iter().sum();
    (bottom_angle_deg - sum_splay_deg).to_radians()
}
