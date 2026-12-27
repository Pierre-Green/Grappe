//! Autofilter : une courbe d'atténuation par boîte, pour égaliser le niveau
//! dans le public et tenir les plafonds de zone.
//!
//! Avec une cible (voir `target`), le niveau visé suit la courbe voulue en chaque
//! point ; sans elle, chaque bande est égalisée séparément.
//!
//! Trois partis pris :
//! - **atténuer seulement** : le gain ne dépasse jamais 0 dB, et rien ne bouge
//!   sous Fmin : le grave a besoin de toutes les boîtes ;
//! - **aucune phase** : les filtres sont à phase linéaire et de même longueur,
//!   le front d'onde reste celui que fixent les splays ;
//! - **le bilan est fait sur les FIR réels**, sur une grille plus fine que celle
//!   de l'optimiseur : un plafond annoncé tenu l'est par le filtre exporté.
//!
//! Chaque bande est un moindres carrés borné (Levenberg-Marquardt projeté),
//! lancé de plusieurs départs dont on garde le meilleur.

mod export;
mod optimizer;
mod report;
mod sampling;

pub use export::{export, file_name, ExportFile};

use super::fir::{interpolate_db, Fir};
use super::peq::{self, Peq, PeqKind};
use super::scene::{AutofilterSettings, PlacedSystem, SoundScene};
use super::target::Aim;
use optimizer::{BandProblem, Transfer, CAP_WEIGHTS};
use sampling::{corridors, fit_weights, regular, Sampling};
use serde::{Deserialize, Serialize};

/// Bandes de réglage, Hz (tiers d'octave nominaux).
const BANDS_HZ: [f64; 23] = [
    100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0,
    3150.0, 4000.0, 5000.0, 6300.0, 8000.0, 10_000.0, 12_500.0, 16_000.0,
];
/// Au-delà, le bilan ne juge plus : l'air domine et le modèle n'est plus recoupé.
const REPORT_MAX_HZ: f64 = 12_500.0;

/// Points par surface pour l'optimiseur ; le bilan en prend davantage.
const FIT_POINTS: f64 = 350.0;

/// Gains d'une grappe, ou d'une enceinte posée seule : `gains_db[boîte][bande]`, du haut vers
/// le bas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrayFilters {
    /// La grappe ou l'enceinte posée.
    pub array_id: String,
    pub gains_db: Vec<Vec<f64>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterSet {
    pub bands_hz: Vec<f64>,
    pub arrays: Vec<ArrayFilters>,
    /// Correction de timbre commune à toutes les boîtes, dB, une valeur par
    /// bande. L'export la met dans les FIR (voir `Timbre`). Vide sans cible.
    #[serde(default)]
    pub common_db: Vec<f64>,
    /// Sous Fmin, `common_db` est la réponse de ces filtres : la carte
    /// montre ce qu'on règle vraiment.
    #[serde(default)]
    pub low_eq: Vec<Peq>,
}

impl FilterSet {
    /// Correction commune à une fréquence, dB.
    pub fn common_db_at(&self, f: f64) -> f64 {
        if self.common_db.is_empty() || self.common_db.len() != self.bands_hz.len() {
            return 0.0;
        }
        interpolate_db(&self.bands_hz, &self.common_db, f)
    }

    /// FIR de chaque boîte d'une grappe ou d'une enceinte posée. `None` si l'ensemble a été calculé pour
    /// une autre composition : mieux vaut aucun filtre qu'un filtre décalé.
    pub fn firs(&self, array_id: &str, boxes: usize, settings: &AutofilterSettings) -> Option<Vec<Fir>> {
        let a = self.arrays.iter().find(|a| a.array_id == array_id)?;
        let fits = a.gains_db.len() == boxes
            && !self.bands_hz.is_empty()
            && a.gains_db.iter().all(|g| g.len() == self.bands_hz.len());
        fits.then(|| a.gains_db.iter().map(|g| Fir::design(&self.bands_hz, g, settings.sample_rate_hz, settings.taps)).collect())
    }
}

/// Un filtre IIR du timbre et sa largeur à mi-gain (cloche seulement).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LowFilter {
    #[serde(flatten)]
    pub filter: Peq,
    pub octaves: Option<f64>,
}

/// La correction commune, partagée à Fmin. Au-dessus, les FIR la portent. En dessous, ils
/// n'agissent pas : elle se règle en IIR sur l'entrée de l'enceinte, donc sur toutes ses
/// voies, dont le raccord ne bouge pas.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timbre {
    /// Part des FIR, dB par bande, jamais positive.
    #[serde(skip)]
    pub fir_db: Vec<f64>,
    /// Baisse de l'ensemble des FIR pour qu'aucun n'amplifie, dB (positive) : à
    /// reporter sur toutes les voies sans FIR.
    pub headroom_db: f64,
    /// Filtres IIR sur l'entrée de chaque enceinte, à régler en plus de cette baisse.
    pub low: Vec<LowFilter>,
}

impl FilterSet {
    /// Première bande que portent les FIR. Le timbre y vaut 0 dB, d'un côté comme de l'autre.
    fn first_fir_band(&self, fir_min_hz: f64) -> usize {
        self.bands_hz.iter().take_while(|f| **f < fir_min_hz).count().min(self.bands_hz.len() - 1)
    }

    /// Remplace la courbe voulue sous Fmin par les filtres qui la suivent.
    fn fit_low_eq(&mut self, fir_min_hz: f64) {
        let first = self.first_fir_band(fir_min_hz);
        let pivot = self.common_db[first];
        let curve: Vec<(f64, f64)> =
            self.bands_hz[..=first].iter().zip(&self.common_db).map(|(f, db)| (*f, db - pivot)).collect();
        self.low_eq = peq::fit(&curve);
        for ((f, _), db) in curve[..first].iter().zip(&mut self.common_db) {
            *db = pivot + peq::response_db(&self.low_eq, *f);
        }
    }

    /// `None` sans cible : il n'y a pas de timbre à corriger.
    pub fn timbre(&self, fir_min_hz: f64) -> Option<Timbre> {
        if self.common_db.is_empty() || self.common_db.len() != self.bands_hz.len() {
            return None;
        }
        let first = self.first_fir_band(fir_min_hz);
        let pivot = self.common_db[first];
        // Les IIR débordent un peu au-dessus de Fmin : les FIR le reprennent.
        let above = |(i, (f, db)): (usize, (&f64, &f64))| if i < first { 0.0 } else { db - pivot - peq::response_db(&self.low_eq, *f) };
        let shape: Vec<f64> = self.bands_hz.iter().zip(&self.common_db).enumerate().map(above).collect();
        let headroom_db = shape.iter().copied().fold(0.0, f64::max);
        Some(Timbre {
            fir_db: shape.iter().map(|g| g - headroom_db).collect(),
            headroom_db,
            low: self
                .low_eq
                .iter()
                .map(|&filter| LowFilter {
                    filter,
                    octaves: (filter.kind == PeqKind::Bell).then(|| filter.octaves()),
                })
                .collect(),
        })
    }
}

/// Dépassement le plus fort d'un plafond, dB (négatif : marge restante).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overshoot {
    pub db: f64,
    pub frequency_hz: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapReport {
    pub surface_id: String,
    pub limit_db: f64,
    /// Dans la zone où les filtres agissent.
    pub controlled: Overshoot,
    /// Sous cette zone : les filtres n'y peuvent rien, ou presque.
    pub below: Overshoot,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutofilterResult {
    pub filters: FilterSet,
    /// Où va la correction commune ; `None` sans cible.
    pub timbre: Option<Timbre>,
    /// Fréquence à partir de laquelle les filtres agissent, Hz.
    pub start_hz: f64,
    /// Fréquence à partir de laquelle ils ont toute leur amplitude, Hz : le
    /// bilan « contrôlé » commence là.
    pub full_hz: f64,
    /// Écart type du niveau dans le public, moyenné sur les bandes réglées.
    pub std_before_db: f64,
    pub std_after_db: f64,
    /// Variation du niveau moyen du public sur ces bandes, dB (négative).
    pub level_change_db: f64,
    /// Bilan de la cible ; `None` sans cible.
    pub target: Option<TargetReport>,
    pub caps: Vec<CapReport>,
}

/// Écart à la cible dans le public, et ce qu'il faut régler sur le système.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetReport {
    /// Écart quadratique moyen (hors tolérance), dB, moyenné sur les bandes réglées. L'écart
    /// moyen de chaque bande en est retiré : c'est la correction commune.
    pub error_before_db: f64,
    pub error_after_db: f64,
    /// Écart restant, signé, dans les 10 % du public les plus proches puis les
    /// plus lointains, dB.
    pub near_error_db: f64,
    pub far_error_db: f64,
    /// À ajouter aux niveaux prédits pour les lire en dB absolus, système réglé
    /// au niveau demandé.
    pub level_offset_db: f64,
    /// Première bande où la correction commune bute sur sa limite d'amplification.
    pub boost_limited_from_hz: Option<f64>,
}

/// Part de l'atténuation maximale permise à une fréquence : 0 jusqu'à
/// `start_hz`, tout une octave plus haut.
fn authority(start_hz: f64, f: f64) -> f64 {
    (f / start_hz).log2().clamp(0.0, 1.0)
}

/// Calcule les filtres de tout ce qui joue, grappes et enceintes posées seules, et fait leur
/// bilan. Une enceinte seule n'a qu'un gain par bande : il règle son poids face aux autres.
pub fn compute(scene: &SoundScene) -> Result<AutofilterResult, String> {
    scene.atmosphere.check()?;
    let settings: AutofilterSettings = scene.autofilter;
    settings.check()?;
    let tuned = scene.tuned();
    let active: Vec<&PlacedSystem> = tuned.iter().map(|t| t.system).collect();
    let aim = Aim::new(scene)?;
    let sampling = Sampling::new(scene, FIT_POINTS, aim.as_ref())?;
    if sampling.audience().next().is_none() {
        return Err("autofilter : il faut au moins une surface de rôle Public".into());
    }

    // Canaux d'ampli : guides consécutifs d'une même grappe, ou enceinte posée seule. Un sub
    // ou une point source d'une grappe n'en a pas : il reste à 0 dB.
    let mut channel = Vec::new();
    let mut neighbours = Vec::new();
    let mut channels = 0;
    for t in &tuned {
        let filtered = t.system.sources.iter().filter(|s| t.filters(s)).count();
        let count = filtered.div_ceil(settings.boxes_per_channel);
        let mut rank = 0;
        channel.extend(t.system.sources.iter().map(|s| {
            t.filters(s).then(|| {
                rank += 1;
                channels + (rank - 1) / settings.boxes_per_channel
            })
        }));
        neighbours.extend((1..count).map(|i| (channels + i - 1, channels + i)));
        channels += count;
    }
    if channels == 0 {
        return Err("autofilter : aucune enceinte à régler. Il faut une line source ou une CCA dans une grappe, ou une enceinte posée seule qui ne soit pas un sub".into());
    }

    let reference = sampling.reference_weights();
    let origins = scene.origins();
    let sloped = regular(&sampling, &reference, &origins);
    let fit = fit_weights(&sampling, &reference, &origins);
    let start_hz = settings.fir_min_hz;

    let mut solution: Vec<Vec<f64>> = Vec::new();
    let transfers = parallel(&BANDS_HZ, |&f| {
        (authority(start_hz, f) > 0.0)
            .then(|| Transfer::new(&sampling.points, &active, f, scene))
            .transpose()
    })
    .into_iter()
    .collect::<Result<Vec<_>, _>>()?;
    for (&f, transfer) in BANDS_HZ.iter().zip(&transfers) {
        let previous = solution.last().cloned().unwrap_or(vec![0.0; channels]);
        let Some(transfer) = transfer else {
            solution.push(vec![0.0; channels]);
            continue;
        };
        let target = corridors(aim.as_ref(), &sampling, &reference, &sloped, f).0;
        let limit = settings.max_attenuation_db * authority(start_hz, f);
        let mut problem = BandProblem {
            transfer,
            sampling: &sampling,
            reference: &reference,
            fit: &fit,
            target: &target,
            channel: &channel,
            neighbours: &neighbours,
            previous: &previous,
            limit,
            cap_weight: CAP_WEIGHTS[0],
        };
        let clamped = previous.iter().map(|p| p.max(-limit)).collect();
        let starts = [vec![0.0; channels], vec![-limit / 2.0; channels], clamped];
        let mut best = starts
            .into_iter()
            .map(|x| problem.descend(x))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .expect("trois départs")
            .0;
        // Le plafond devient de plus en plus cher, depuis la solution trouvée :
        // le poser d'emblée très cher rend le problème raide et piège la descente.
        if sampling.zones.iter().any(|z| z.surface.max_relative_db.is_some()) {
            for w in &CAP_WEIGHTS[1..] {
                problem.cap_weight = *w;
                best = problem.descend(best).0;
            }
        }
        solution.push(best);
    }

    let mut first = 0;
    let arrays = active
        .iter()
        .map(|a| {
            let boxes = first..first + a.sources.len();
            first = boxes.end;
            ArrayFilters {
                array_id: a.id.into(),
                gains_db: boxes
                    .map(|b| solution.iter().map(|band| channel[b].map_or(0.0, |c| band[c])).collect())
                    .collect(),
            }
        })
        .collect();
    let filters = FilterSet { bands_hz: BANDS_HZ.to_vec(), arrays, common_db: Vec::new(), low_eq: Vec::new() };
    report::report(scene, &active, aim.as_ref(), filters, start_hz)
}

/// Applique `job` à chaque élément, un fil par cœur, résultats dans l'ordre.
fn parallel<T: Sync, R: Send>(items: &[T], job: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(items.len());
    let mut out: Vec<(usize, R)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(item) = items.get(i) else { break done };
                        done.push((i, job(item)));
                    }
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().expect("calcul interrompu")).collect()
    });
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}
