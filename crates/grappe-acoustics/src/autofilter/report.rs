//! Le bilan des filtres : ce que donnent les FIR réels, sur une grille plus fine
//! que celle de l'optimiseur.

use super::super::fir::Fir;
use super::super::scene::{PlacedSystem, SoundScene};
use super::super::target::{Aim, Corridor};
use super::optimizer::Transfer;
use super::sampling::{corridors, edge_weights, regular, Sampling};
use super::{
    authority, parallel, AutofilterResult, CapReport, FilterSet, Overshoot, TargetReport, BANDS_HZ,
    REPORT_MAX_HZ,
};

const CHECK_POINTS: f64 = 1500.0;

/// Amplification maximale de la correction commune par rapport à 1 kHz, dB :
/// au-delà, elle mangerait la réserve de la compression.
const MAX_COMMON_BOOST_DB: f64 = 6.0;

/// Bilan des filtres réels, bande par bande, sur une grille fine.
pub(super) fn report(
    scene: &SoundScene,
    active: &[&PlacedSystem],
    aim: Option<&Aim>,
    mut filters: FilterSet,
    start_hz: f64,
) -> Result<AutofilterResult, String> {
    let sampling = Sampling::new(scene, CHECK_POINTS, aim)?;
    let reference = sampling.reference_weights();
    let origins = scene.origins();
    let sloped = regular(&sampling, &reference, &origins);
    let edge = edge_weights(&sampling, &reference, &origins);
    let firs: Vec<Fir> = active
        .iter()
        .flat_map(|a| filters.firs(a.id, a.sources.len(), &scene.autofilter).expect("filtres de ces enceintes"))
        .collect();

    struct Band {
        f: f64,
        std: [f64; 2],
        mean: [f64; 2],
        over: Vec<f64>,
        /// Écart à la cible avant et après, et moyenne visée.
        error: [f64; 2],
        wanted: f64,
        edges: [f64; 2],
    }
    let bands: Vec<f64> = BANDS_HZ.iter().copied().filter(|f| *f <= REPORT_MAX_HZ).collect();
    let results = parallel(&bands, |&f| -> Result<Band, String> {
        let transfer = Transfer::new(&sampling.points, active, f, scene)?;
        let gains: Vec<f64> =
            firs.iter().map(|h| 20.0 * h.gain_at(f).abs().max(1e-6).log10()).collect();
        let summary = |levels: &[f64]| {
            let mean: f64 = levels.iter().zip(&reference).map(|(l, w)| l * w).sum();
            let var: f64 =
                levels.iter().zip(&reference).map(|(l, w)| w * (l - mean).powi(2)).sum();
            (mean, var.sqrt())
        };
        let (target, wanted) = corridors(aim, &sampling, &reference, &sloped, f);
        let error = |levels: &[f64], mean: f64| {
            let square = |((l, t), w): ((&f64, &Corridor), &f64)| w * t.error(l - mean).powi(2);
            levels.iter().zip(&target).zip(&reference).map(square).sum::<f64>().sqrt()
        };
        let raw = transfer.levels(&vec![0.0; transfer.boxes], None);
        let before = summary(&raw);
        let levels = transfer.levels(&gains, None);
        let after = summary(&levels);
        let error = [error(&raw, before.0), error(&levels, after.0)];
        let edges = [0, 1].map(|i| {
            let gap = |((l, t), w): ((&f64, &Corridor), &f64)| w * t.error(l - after.0);
            levels.iter().zip(&target).zip(&edge[i]).map(gap).sum::<f64>()
        });
        let over = sampling
            .zones
            .iter()
            .filter_map(|z| {
                let cap = z.surface.max_relative_db?;
                let peak = levels[z.range.clone()].iter().copied().fold(f64::NEG_INFINITY, f64::max);
                Some(peak - after.0 - cap)
            })
            .collect();
        Ok(Band { f, std: [before.1, after.1], mean: [before.0, after.0], over, error, wanted, edges })
    })
    .into_iter()
    .collect::<Result<Vec<_>, _>>()?;

    // Ce qui manque en moyenne dans chaque bande est le même pour toutes les
    // boîtes : c'est une égalisation du système, rapportée ici à 1 kHz.
    let mut level_offset_db = 0.0;
    let mut boost_limited_from_hz = None;
    if aim.is_some() {
        let missing = |b: &Band| b.wanted - b.mean[1];
        level_offset_db =
            results.iter().find(|b| b.f == 1000.0).map(missing).expect("la bande de 1 kHz");
        for b in &results {
            let needed = missing(b) - level_offset_db;
            if needed > MAX_COMMON_BOOST_DB && boost_limited_from_hz.is_none() {
                boost_limited_from_hz = Some(b.f);
            }
            filters.common_db.push(needed.min(MAX_COMMON_BOOST_DB));
        }
        let last = *filters.common_db.last().expect("des bandes");
        filters.common_db.resize(filters.bands_hz.len(), last);
        filters.fit_low_eq(start_hz);
    }

    let controlled = |f: f64| authority(start_hz, f) >= 1.0;
    let acting: Vec<&Band> = results.iter().filter(|b| controlled(b.f)).collect();
    let average = |value: &dyn Fn(&Band) -> f64| {
        acting.iter().map(|b| value(b)).sum::<f64>() / acting.len().max(1) as f64
    };
    let target = aim.map(|_| TargetReport {
        error_before_db: average(&|b| b.error[0]),
        error_after_db: average(&|b| b.error[1]),
        near_error_db: average(&|b| b.edges[0]),
        far_error_db: average(&|b| b.edges[1]),
        level_offset_db,
        boost_limited_from_hz,
    });
    let worst = |i: usize, inside: bool| {
        results
            .iter()
            .filter(|b| controlled(b.f) == inside)
            .map(|b| Overshoot { db: b.over[i], frequency_hz: b.f })
            .max_by(|a, b| a.db.total_cmp(&b.db))
            .expect("des bandes de part et d'autre de Fmin")
    };
    let caps = sampling
        .zones
        .iter()
        .filter_map(|z| Some((z.surface.id.clone(), z.surface.max_relative_db?)))
        .enumerate()
        .map(|(i, (surface_id, limit_db))| CapReport {
            surface_id,
            limit_db,
            controlled: worst(i, true),
            below: worst(i, false),
        })
        .collect();
    Ok(AutofilterResult {
        start_hz,
        full_hz: 2.0 * start_hz,
        std_before_db: average(&|b| b.std[0]),
        std_after_db: average(&|b| b.std[1]),
        level_change_db: average(&|b| b.mean[1] - b.mean[0]),
        caps,
        target,
        timbre: filters.timbre(start_hz),
        filters,
    })
}
