//! Export « cadre » : pour chaque boîte d'une grappe, les efforts que reçoit
//! le cadre d'un flanc (`sa303_rigging_frame`) sur chacune de ses goupilles,
//! pour le modèle Ansys de la tôle seule et l'optimisation topologique sur
//! l'ensemble des pires cas.
//!
//! Aucune statique nouvelle ici : le solveur de grappe résout chaque jonction
//! sur le corps libre de tout ce qui pend en dessous (ou repose au-dessus, en
//! stack). Ce module **redistribue** ces efforts boîte par boîte — une boîte
//! reçoit la jonction au-dessus, la jonction en dessous, et le bumper ou le
//! pull-back — et vérifie que chaque boîte est en équilibre avec son poids.
//! Ce résidu est le contrôle : s'il n'est pas nul, la redistribution est fausse.
//!
//! Repère de chaque boîte : celui du modèle d'enceinte (x vers l'arrière, y
//! vers le haut, origine au milieu). Unités : mm, N, mm/s², N·mm.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::bumper::{BumperBarModel, BumperModel};
use crate::cluster::{compute_cluster, Cluster, Compartment, ImpossibleConfiguration};
use crate::settings::Settings;
use crate::speaker::{SpeakerGeometry, RiggedSpeaker};
use crate::vector::Vec2;

/// Écrite dans chaque boîte exportée : le fichier doit se relire sans ce code.
pub const SIGN_CONVENTION: &str = "forceN = effort exercé PAR la pièce attachée SUR le cadre \
     d'un flanc, repère de la boîte (x vers l'arrière, y vers le haut), N, k_dyn inclus. \
     acceleration = valeur à saisir dans Ansys (accélération imposée au repère, donc vers le \
     haut pour une pesanteur vers le bas), mm/s². Équilibre : Σ forceN des deux flancs = \
     masse × acceleration ; Σ moments des forceN autour du CdG = 0.";

/// Stack : le solveur place les pions du bumper sur la silhouette du bumper,
/// sous la boîte, pas dans ses trous. Les efforts sont justes en résultante et
/// en moment, mais appliqués hors du cadre.
const STACK_BUMPER_WARNING: &str = "Stack : bumper_front et bumper_rear sont les pions du \
     bumper tels que le solveur les place (silhouette du bumper, sous la boîte), pas des \
     trous du cadre. Résultante et moment justes, points d'application à reporter sur les \
     vraies goupilles avant usage dans Ansys.";

/// Une goupille active du cadre.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FramePin {
    pub pos_mm: [f64; 2],
    pub force_n: [f64; 2],
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameResiduals {
    /// Σ forceN (deux flancs) − masse × acceleration, N.
    pub sum_f: [f64; 2],
    /// Σ (pos − CdG) × forceN (deux flancs), N·mm.
    pub sum_m: f64,
}

/// Une boîte d'une configuration : une ligne du fichier JSON Lines.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameBox {
    pub config: String,
    /// `flown` ou `stacked`.
    pub mode: Compartment,
    /// Description de l'accroche retenue (trou(s), barre), vol seulement.
    pub rigging: Option<String>,
    /// Tension du pull-back, N (0 sans pull-back).
    pub pull_back_n: f64,
    /// Assiette de la boîte, degrés (repère monde, positif = nez vers le bas).
    pub tilt_deg: f64,
    pub box_index: usize,
    pub box_count: usize,
    pub speaker_model_id: String,
    pub splay_above: Option<f64>,
    pub splay_below: Option<f64>,
    pub k_dyn: f64,
    pub acceleration: [f64; 2],
    pub box_mass_kg: f64,
    pub box_cg_mm: [f64; 2],
    /// Part de la boîte portée par un flanc. Le solveur suppose les deux
    /// flancs identiques et la charge symétrique : 0,5.
    pub flank_share: f64,
    pub pins: BTreeMap<String, FramePin>,
    pub sign_convention: &'static str,
    pub residuals: FrameResiduals,
    /// Limites connues du cas, en clair. Vide le plus souvent.
    pub warnings: Vec<String>,
}

/// Nom d'une goupille de couronne, comme dans Fusion : `s0`, `s10.5`, `s20`.
pub fn crown_pin_name(splay_deg: f64) -> String {
    format!("s{splay_deg}")
}

fn arr(v: Vec2) -> [f64; 2] {
    [v.x, v.y]
}

/// Accumulateur d'efforts d'une boîte, repère global, par flanc.
#[derive(Default)]
struct Pins(BTreeMap<String, (Vec2, Vec2)>);

impl Pins {
    /// Ajoute `force` (globale, par flanc) à la goupille `name` située en
    /// `local` (repère de la boîte). Deux pièces sur la même goupille
    /// s'additionnent.
    fn add(&mut self, name: String, local: Vec2, force: Vec2) {
        let entry = self.0.entry(name).or_insert((local, Vec2::ZERO));
        entry.1 = entry.1 + force;
    }
}

/// Efforts sur le cadre de chaque boîte de la grappe, une entrée par boîte,
/// du haut vers le bas.
pub fn frame_export(
    speaker_models: &[RiggedSpeaker],
    cluster: &Cluster,
    settings: &Settings,
    bumper: &BumperModel,
    bumper_bars: &[BumperBarModel],
) -> Result<Vec<FrameBox>, ImpossibleConfiguration> {
    let result = compute_cluster(speaker_models, cluster, settings, bumper, bumper_bars)?;
    let models: Vec<&RiggedSpeaker> = cluster
        .speaker_model_ids
        .iter()
        .map(|id| {
            speaker_models.iter().find(|m| &m.id == id).ok_or_else(|| ImpossibleConfiguration {
                reason: format!("Enceinte \"{id}\" introuvable."),
            })
        })
        .collect::<Result<_, _>>()?;
    let geos: Vec<SpeakerGeometry> = models.iter().map(|m| SpeakerGeometry::compute(&m.mechanical)).collect();
    let n = models.len();
    let share = settings.share_per_flank;
    let flown = cluster.compartment == Compartment::Flown;
    let splays: Vec<f64> = cluster.joints.iter().map(|j| j.splay).collect();
    let mut pins: Vec<Pins> = (0..n).map(|_| Pins::default()).collect();

    // --- Jonctions -----------------------------------------------------------
    //
    // Le solveur rend, par flanc et en global, ce que la quincaillerie subit :
    // `f_pivot_global = −f_piv·share` et `f_orientation_global = −f_ori·share`,
    // où `f_piv`/`f_ori` agissent sur le corps libre (les boîtes du dessous en
    // vol, celles du dessus en stack). La bielle est un élément à deux forces :
    // son effort est le même à ses deux goupilles, au signe près. La barre
    // arrière reçoit l'effort de couronne et le passe, moment compris, à la
    // paire ancrage/verrou de la boîte du dessous (`f_anchor/latch_global`,
    // déjà « sur la boîte »).
    for (i, j) in result.joints.iter().enumerate() {
        let (upper, lower) = (i, i + 1);
        let s = splays[i];
        // Sur la boîte du haut de la jonction : bielle en `hb`, barre en couronne.
        let (on_upper_pivot, on_upper_crown) = if flown {
            (j.f_pivot_global, j.f_orientation_global)
        } else {
            (-j.f_pivot_global, -j.f_orientation_global)
        };
        pins[upper].add("pivot_bottom".into(), geos[upper].hb, on_upper_pivot);
        pins[upper].add(crown_pin_name(s), geos[upper].crown(s), on_upper_crown);
        // Sur la boîte du bas : l'autre bout de la bielle, et la paire.
        pins[lower].add("pivot_top".into(), geos[lower].ht, -on_upper_pivot);
        pins[lower].add("anchor".into(), geos[lower].anchor_local, j.f_anchor_global);
        pins[lower].add("latch".into(), geos[lower].latch_local, j.f_latch_global);
    }

    let bv = &result.bumper_view;
    let to_local = |k: usize, p: Vec2| {
        let sp = result.speakers[k];
        (p - sp.o).rotate_transpose(sp.phi)
    };
    if flown {
        // --- Bumper sur la boîte du haut --------------------------------------
        // `pivot_force_global` est ce que subit le pion du bumper ; la bielle
        // `pivot_bar` rend l'opposé à la charnière haute. La barre
        // `orientation_bar` est encastrée sur la paire : `f_pair_*` sont déjà
        // les efforts sur la boîte.
        let (Some(pf), Some(fa), Some(fl)) =
            (bv.pivot_force_global, bv.f_pair_anchor_global, bv.f_pair_latch_global)
        else {
            return Err(ImpossibleConfiguration { reason: "Efforts du bumper absents.".into() });
        };
        pins[0].add("pivot_top".into(), geos[0].ht, -pf);
        pins[0].add("anchor".into(), geos[0].anchor_local, fa);
        pins[0].add("latch".into(), geos[0].latch_local, fl);
        // --- Pull-back sur la boîte du bas -------------------------------------
        if let (Some(point), Some(dir)) = (result.pull_back_point_global, result.pull_back_direction_global) {
            if result.pull_back_tension_n > 0.0 {
                let force = dir * (result.pull_back_tension_n * share);
                pins[n - 1].add("pull_back".into(), to_local(n - 1, point), force);
            }
        }
    } else {
        // --- Bumper sous la boîte du bas (stack) ------------------------------
        // Les deux pions du bumper : ce qu'ils subissent est la pile qui appuie,
        // le cadre reçoit l'opposé.
        let (Some(pf), Some(pp), Some(of), Some(op)) = (
            bv.pivot_force_global,
            bv.pivot_point_global,
            bv.orientation_force_global,
            bv.orientation_point_global,
        ) else {
            return Err(ImpossibleConfiguration { reason: "Efforts du bumper absents.".into() });
        };
        pins[n - 1].add("bumper_front".into(), to_local(n - 1, pp), -pf);
        pins[n - 1].add("bumper_rear".into(), to_local(n - 1, op), -of);
    }

    // --- Une boîte par entrée -------------------------------------------------
    let k_dyn = settings.dynamic_factor;
    let g_mm = settings.gravity * 1000.0;
    let rigging = bv.rigging.as_ref().map(|r| {
        let holes: Vec<&str> = r.points.iter().map(|p| p.label.as_str()).collect();
        holes.join(" + ")
    });
    Ok(pins
        .into_iter()
        .enumerate()
        .map(|(k, box_pins)| {
            let sp = result.speakers[k];
            let model = models[k];
            let mass = model.mechanical.mass_kg;
            let cg = Vec2::new(model.mechanical.cg[0], model.mechanical.cg[1]);
            // Accélération imposée au repère : k_dyn·g vers le haut du monde,
            // vue dans le repère de la boîte.
            let acceleration = Vec2::new(0.0, k_dyn * g_mm).rotate_transpose(sp.phi);
            let mut sum_f = acceleration * (-mass / 1000.0);
            let mut sum_m = 0.0;
            let pins: BTreeMap<String, FramePin> = box_pins
                .0
                .into_iter()
                .map(|(name, (local, force_global))| {
                    let force = force_global.rotate_transpose(sp.phi);
                    sum_f = sum_f + force * (1.0 / share);
                    sum_m += (local - cg).cross(force) / share;
                    (name, FramePin { pos_mm: arr(local), force_n: arr(force) })
                })
                .collect();
            FrameBox {
                config: cluster.name.clone(),
                mode: cluster.compartment,
                rigging: rigging.clone(),
                pull_back_n: result.pull_back_tension_n,
                tilt_deg: sp.phi.to_degrees(),
                box_index: k,
                box_count: n,
                speaker_model_id: model.id.clone(),
                splay_above: k.checked_sub(1).map(|i| splays[i]),
                splay_below: splays.get(k).copied(),
                k_dyn,
                acceleration: arr(acceleration),
                box_mass_kg: mass,
                box_cg_mm: arr(cg),
                flank_share: share,
                pins,
                sign_convention: SIGN_CONVENTION,
                residuals: FrameResiduals { sum_f: arr(sum_f), sum_m },
                warnings: if !flown && k == n - 1 {
                    vec![STACK_BUMPER_WARNING.to_string()]
                } else {
                    Vec::new()
                },
            }
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Export en lot
// ---------------------------------------------------------------------------

/// Ce que l'export en lot parcourt. Toutes les combinaisons de splays sont
/// hors de portée (8^(n−1) par taille) : le lot prend des grappes à splay
/// uniforme, une par cran de la grille, plus les grappes réelles passées dans
/// `extra_clusters`. La superposition côté Python fait le reste.
#[derive(Clone, Debug)]
pub struct FrameBatchSpec {
    pub speaker_model_id: String,
    pub bumper_model_id: String,
    /// Tailles de grappe suspendue. Chaque taille est accrochée à chaque trou
    /// du bumper et de chaque montage de barre (1 point, assiette libre).
    pub flown_sizes: Vec<usize>,
    /// Assiettes visées à 2 points (bumper, puis barre), degrés.
    pub pair_tilts: Vec<f64>,
    /// Assiettes visées avec pull-back (tension qui tient l'assiette), degrés.
    pub pull_back_tilts: Vec<f64>,
    pub stack_sizes: Vec<usize>,
    /// Angle de l'enceinte du bas en stack, degrés.
    pub stack_tilts: Vec<f64>,
    /// Grappes à ajouter telles quelles (catalogue livré, grappes enregistrées).
    pub extra_clusters: Vec<Cluster>,
}

impl FrameBatchSpec {
    pub fn new(speaker_model_id: impl Into<String>, bumper_model_id: impl Into<String>) -> Self {
        Self {
            speaker_model_id: speaker_model_id.into(),
            bumper_model_id: bumper_model_id.into(),
            flown_sizes: (1..=16).collect(),
            pair_tilts: vec![-10.0, -5.0, 0.0, 5.0, 10.0],
            pull_back_tilts: vec![-15.0, -10.0, -5.0, 5.0, 10.0, 15.0],
            stack_sizes: (1..=5).collect(),
            stack_tilts: vec![-10.0, -5.0, 0.0, 5.0, 10.0],
            extra_clusters: Vec::new(),
        }
    }
}

/// Bilan d'un lot : combien de configurations ont été calculées, et celles
/// que le solveur refuse, avec sa raison. Jamais écartées en silence.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameBatchSummary {
    pub configs: usize,
    pub boxes: usize,
    pub skipped: Vec<(String, String)>,
}

fn base_cluster(spec: &FrameBatchSpec, name: String, compartment: Compartment, splays: &[f64]) -> Cluster {
    use crate::cluster::{JointSetting, RiggingRequest};
    Cluster {
        id: name.clone(),
        name,
        speaker_model_ids: vec![spec.speaker_model_id.clone(); splays.len() + 1],
        compartment,
        joints: splays.iter().map(|&splay| JointSetting { splay }).collect(),
        imposed_tilt: None,
        pull_back_angle: None,
        pull_back_enabled: false,
        manual_pull_back_tension_n: None,
        rigging: RiggingRequest::default(),
        bumper_model_id: spec.bumper_model_id.clone(),
        bumper_height: 0.0,
    }
}

/// Les configurations du lot, dans un ordre stable. Le nom de chaque grappe
/// l'identifie de façon unique : c'est la clé `config` des lignes exportées.
pub fn frame_batch_clusters(
    spec: &FrameBatchSpec,
    speaker_models: &[RiggedSpeaker],
    bumper: &BumperModel,
    bumper_bars: &[BumperBarModel],
) -> Result<Vec<Cluster>, ImpossibleConfiguration> {
    use crate::cluster::{single_point_tilts, RiggingSupport};
    let model = speaker_models
        .iter()
        .find(|m| m.id == spec.speaker_model_id)
        .ok_or_else(|| ImpossibleConfiguration {
            reason: format!("Enceinte \"{}\" introuvable.", spec.speaker_model_id),
        })?;
    let grid = &model.mechanical.splay_grid;
    // Une taille n donne une grappe par cran ; une boîte seule, une seule.
    let patterns = |n: usize| -> Vec<(String, Vec<f64>)> {
        if n <= 1 {
            vec![("-".into(), Vec::new())]
        } else {
            grid.iter().map(|&s| (format!("{s}"), vec![s; n - 1])).collect()
        }
    };
    let mut clusters = Vec::new();
    for &n in &spec.flown_sizes {
        for (splay, splays) in patterns(n) {
            let base = base_cluster(spec, String::new(), Compartment::Flown, &splays);
            // 1 point : chaque trou de chaque famille, à l'assiette qu'il donne.
            let mut bumper_probe = base.clone();
            bumper_probe.rigging.support = RiggingSupport::Bumper;
            let mut probes = vec![bumper_probe];
            let bar_mounts = bumper
                .bar(bumper_bars)
                .map_or(0, |b| crate::bumper::bar_mounts(&bumper.rigging, &b.geometry).len());
            for mount in 0..bar_mounts {
                let mut p = base.clone();
                p.rigging.support = RiggingSupport::Bar;
                p.rigging.bar_mount_index = Some(mount);
                probes.push(p);
            }
            for probe in probes {
                for hole in single_point_tilts(speaker_models, &probe, bumper, bumper_bars)? {
                    let mut c = probe.clone();
                    c.imposed_tilt = Some(hole.tilt_deg);
                    c.name = format!("flown {n}u splay {splay} 1pt {}", hole.label);
                    c.id = c.name.clone();
                    clusters.push(c);
                }
            }
            // 2 points.
            for support in [RiggingSupport::Bumper, RiggingSupport::Bar] {
                for &tilt in &spec.pair_tilts {
                    let mut c = base.clone();
                    c.rigging.support = support;
                    c.rigging.points = 2;
                    c.imposed_tilt = Some(tilt);
                    c.name = format!("flown {n}u splay {splay} 2pts {support:?} tilt {tilt}");
                    c.id = c.name.clone();
                    clusters.push(c);
                }
            }
            // Pull-back, dès qu'il y a une boîte du bas distincte.
            if n >= 2 {
                for &tilt in &spec.pull_back_tilts {
                    let mut c = base.clone();
                    c.pull_back_enabled = true;
                    c.imposed_tilt = Some(tilt);
                    c.name = format!("flown {n}u splay {splay} pullback tilt {tilt}");
                    c.id = c.name.clone();
                    clusters.push(c);
                }
            }
        }
    }
    for &n in &spec.stack_sizes {
        for (splay, splays) in patterns(n) {
            for &tilt in &spec.stack_tilts {
                let mut c = base_cluster(spec, String::new(), Compartment::Stacked, &splays);
                c.imposed_tilt = Some(tilt);
                c.name = format!("stacked {n}u splay {splay} tilt {tilt}");
                c.id = c.name.clone();
                clusters.push(c);
            }
        }
    }
    clusters.extend(spec.extra_clusters.iter().cloned());
    Ok(clusters)
}

/// Calcule chaque configuration du lot et passe ses boîtes à `sink`, une par
/// une : un lot complet fait des centaines de milliers de boîtes, inutile de
/// les garder en mémoire.
pub fn frame_batch(
    spec: &FrameBatchSpec,
    speaker_models: &[RiggedSpeaker],
    settings: &Settings,
    bumper: &BumperModel,
    bumper_bars: &[BumperBarModel],
    mut sink: impl FnMut(FrameBox),
) -> Result<FrameBatchSummary, ImpossibleConfiguration> {
    let mut summary = FrameBatchSummary::default();
    for cluster in frame_batch_clusters(spec, speaker_models, bumper, bumper_bars)? {
        match frame_export(speaker_models, &cluster, settings, bumper, bumper_bars) {
            Ok(boxes) => {
                summary.configs += 1;
                summary.boxes += boxes.len();
                boxes.into_iter().for_each(&mut sink);
            }
            Err(e) => summary.skipped.push((cluster.name, e.reason)),
        }
    }
    Ok(summary)
}

/// Le lot au format JSON Lines : une ligne par couple (configuration, boîte),
/// la clé `config` étant le nom unique de la configuration.
pub fn write_frame_batch_jsonl(
    spec: &FrameBatchSpec,
    speaker_models: &[RiggedSpeaker],
    settings: &Settings,
    bumper: &BumperModel,
    bumper_bars: &[BumperBarModel],
    out: &mut impl std::io::Write,
) -> std::io::Result<FrameBatchSummary> {
    let mut error: Option<std::io::Error> = None;
    let summary = frame_batch(spec, speaker_models, settings, bumper, bumper_bars, |b| {
        if error.is_some() {
            return;
        }
        let line = serde_json::to_string(&b).map_err(std::io::Error::other);
        if let Err(e) = line.and_then(|l| writeln!(out, "{l}")) {
            error = Some(e);
        }
    })
    .map_err(|e| std::io::Error::other(e.reason))?;
    match error {
        Some(e) => Err(e),
        None => Ok(summary),
    }
}
