//! Le gain qui amène chaque grappe, et chaque enceinte posée, à la cible dans sa
//! zone. Les subs disent le niveau attendu en chaque place (voir `target`) :
//! c'est lui qu'un rappel ou un front-fill doit rejoindre, sans le dépasser.
//!
//! **Zone.** Une place revient à la source la plus forte **à gain égal** : le
//! découpage ne dépend donc pas des gains déjà réglés.
//!
//! **Référence.** Les niveaux sont relatifs, faute de sensibilité mesurée : on ne
//! sait pas dire le gain d'un système entier. La grappe principale de la façade
//! garde le sien, et les autres sont réglées pour être aussi près de leur
//! cible qu'elle l'est de la sienne.
//!
//! **Débordement.** On compte ce que les autres sources envoient déjà dans la
//! zone : un rappel ne fait que compléter la façade. Une source n'est jamais
//! poussée au-delà de ce qu'il lui faudrait seule : sans cette borne, deux zones
//! qui se recouvrent se feraient monter l'une l'autre sans fin.
//!
//! **Sans les filtres.** L'autofilter dépend des gains ; en tenir compte ici
//! ferait courir l'un après l'autre. Le gain se règle d'abord, les filtres
//! retouchent ensuite.

use super::field::{BandSelection, Field};
use super::predict::weights;
use super::scene::{SoundScene, SurfaceRole};
use super::target::Aim;
use glam::DVec3;
use serde::Serialize;

/// Tiers d'octave comparés : là où l'intelligibilité se joue, et où la voie coax
/// fait la directivité.
const BANDS_HZ: [f64; 7] = [1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0];
const SPACING_M: f64 = 1.0;
/// Pas des gains proposés, dB.
const STEP_DB: f64 = 0.5;
/// Écart de niveau en dessous duquel deux sources sont à égalité, dB : sur l'axe
/// d'un système gauche/droite, l'arrondi ne doit pas décider.
const TIE_DB: f64 = 0.01;
/// En dessous de cette part de l'énergie voulue, la source n'apporte rien.
const USEFUL_SHARE: f64 = 0.1;
/// Profondeur de la façade, m : au-delà, une grappe est un rappel.
const FRONT_DEPTH_M: f64 = 15.0;
const ITERATIONS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GainStatus {
    /// Garde son gain : les autres se calent sur elle.
    Reference,
    Proposed,
    /// Les autres sources atteignent déjà la cible dans sa zone.
    Covered,
    /// N'est la plus forte nulle part dans le public.
    NoZone,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GainProposal {
    /// Grappe ou enceinte posée.
    pub id: String,
    pub status: GainStatus,
    /// dB ; seulement pour `Reference` et `Proposed`.
    pub gain_db: Option<f64>,
}

fn energy(db: f64) -> f64 {
    10f64.powf(db / 10.0)
}

/// Un gain par source active hors subs. Vide sans cible ou sans public.
pub fn propose(scene: &SoundScene) -> Result<Vec<GainProposal>, String> {
    scene.atmosphere.check()?;
    let Some(aim) = Aim::new(scene)? else { return Ok(Vec::new()) };

    let (mut points, mut area, mut aimed): (Vec<DVec3>, Vec<f64>, Vec<f64>) = Default::default();
    for s in scene.surfaces.iter().filter(|s| s.enabled && s.role == SurfaceRole::Audience) {
        s.check()?;
        let grid = s.grid(SPACING_M);
        let w = weights(grid.columns, grid.rows, s.front_width, s.rear_width);
        let scale = s.length * (s.front_width + s.rear_width) / 2.0 / w.iter().sum::<f64>();
        aimed.extend(aim.levels_on(s, &grid.points, grid.columns)?);
        area.extend(w.iter().map(|w| w * scale));
        points.extend(grid.points);
    }
    let sources = Field::new(scene, None).split();
    if points.is_empty() || sources.is_empty() {
        return Ok(Vec::new());
    }

    // Énergie de chaque source à gain nul, par bande et par point.
    let current = |id: &str| {
        let mut all = scene.arrays.iter().chain(&scene.cabinets);
        all.find(|s| s.id == id).map_or(0.0, |s| s.gain_db)
    };
    let mut fields: Vec<Vec<Vec<f64>>> = Vec::new();
    for (id, field) in &sources {
        let own = current(id);
        let mut bands = Vec::new();
        for frequency_hz in BANDS_HZ {
            let lines = BandSelection::ThirdOctave { frequency_hz }.lines()?;
            let levels = field.levels_db(&points, &lines);
            bands.push(levels.iter().map(|l| energy(l - own)).collect());
        }
        fields.push(bands);
    }

    let n = sources.len();
    let mean_db = |j: usize, p: usize| {
        10.0 * fields[j].iter().map(|b| b[p].log10()).sum::<f64>() / BANDS_HZ.len() as f64
    };
    let stronger = |p: usize| move |a: usize, b: usize| if mean_db(b, p) > mean_db(a, p) + TIE_DB { b } else { a };
    let zone: Vec<usize> = (0..points.len())
        .map(|p| (0..n).reduce(stronger(p)).expect("une source"))
        .collect();
    let mut sizes = vec![0.0; n];
    zone.iter().zip(&area).for_each(|(&z, a)| sizes[z] += a);

    // La référence : de la façade, la grappe qui couvre le plus de public. À peu
    // près à égalité (gauche et droite), la première. Une grappe passe avant une
    // enceinte posée.
    let place = |i: usize| scene.arrays.iter().find(|a| a.id == sources[i].0).map(|a| a.x);
    let useful: Vec<usize> = (0..n).filter(|&i| sizes[i] > 0.0).collect();
    let front = useful.iter().filter_map(|&i| place(i)).fold(f64::INFINITY, f64::min);
    let in_front = |i: usize| front.is_infinite() || place(i).is_some_and(|x| x <= front + FRONT_DEPTH_M);
    let candidates: Vec<usize> = useful.into_iter().filter(|&i| in_front(i)).collect();
    let largest = candidates.iter().map(|&i| sizes[i]).fold(0.0, f64::max);
    let reference = *candidates.iter().find(|&&i| sizes[i] > 0.8 * largest).expect("une zone");

    // `share[i][j]` : énergie de `j` dans la zone de `i`, rapportée à la cible.
    // Chaque bande est ramenée à la référence : le timbre commun ne compte pas.
    let mut share = vec![vec![0.0; n]; n];
    for (b, f) in BANDS_HZ.into_iter().enumerate() {
        let mut band = vec![vec![0.0; n]; n];
        for p in 0..points.len() {
            let weight = area[p] / sizes[zone[p]] / energy(aim.group.band_level_db(aimed[p], f));
            for j in 0..n {
                band[zone[p]][j] += weight * fields[j][b][p];
            }
        }
        let scale = band[reference][reference] * BANDS_HZ.len() as f64;
        for i in 0..n {
            for j in 0..n {
                share[i][j] += band[i][j] / scale;
            }
        }
    }

    // Ce qu'il faut à chacune, seule dans sa zone, pour être aussi près de sa
    // cible que la référence : c'est le départ, et la borne.
    let own = share[reference][reference] * energy(current(sources[reference].0));
    let alone: Vec<f64> =
        (0..n).map(|i| if sizes[i] > 0.0 { own / share[i][i] } else { 0.0 }).collect();
    let mut gains = alone.clone();
    let total = |i: usize, gains: &[f64]| -> f64 { share[i].iter().zip(gains).map(|(s, g)| s * g).sum() };
    for _ in 0..ITERATIONS {
        for i in (0..n).filter(|&i| i != reference && sizes[i] > 0.0) {
            let wanted = total(reference, &gains);
            let others = total(i, &gains) - share[i][i] * gains[i];
            gains[i] = ((wanted - others) / share[i][i]).clamp(0.0, alone[i]);
        }
    }

    let wanted = total(reference, &gains);
    let proposal = |i: usize| {
        let (status, gain_db) = if i == reference {
            (GainStatus::Reference, Some(current(sources[i].0)))
        } else if sizes[i] == 0.0 {
            (GainStatus::NoZone, None)
        } else if share[i][i] * gains[i] < USEFUL_SHARE * wanted {
            (GainStatus::Covered, None)
        } else {
            let db = 10.0 * gains[i].log10();
            (GainStatus::Proposed, Some((db / STEP_DB).round() * STEP_DB + 0.0))
        };
        GainProposal { id: sources[i].0.into(), status, gain_db }
    };
    Ok((0..n).map(proposal).collect())
}
