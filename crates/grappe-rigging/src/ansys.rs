//! Export Ansys de la popup Bumper : tout ce qu'il faut saisir dans Ansys
//! Mechanical pour reproduire la configuration courante sur le modèle du
//! **bumper seul**, dans son repère CAO, avec les contrôles d'équilibre que la
//! simulation doit retrouver.
//!
//! Dans Ansys le bumper ne bouge pas : ce sont les efforts et la gravité qui
//! tournent. Tout vecteur calculé dans le repère monde du solveur passe dans
//! le repère bumper par `v_bumper = Rx(−θ) · v_monde`, θ étant l'assiette du
//! bumper (θ > 0 quand l'avant descend). Repère CAO : X latéral (plan de
//! symétrie X = 0), Y longitudinal **vers l'arrière**, Z vers le haut — voir
//! `crate::bumper::BumperCad`. Unités : mm, N, mm/s², N·mm.
//!
//! La grappe n'entre que par les efforts sur les alésages des 4 barres de
//! liaison — 1 par bielle avant, 2 par barre arrière avec leur moment (grappe seule,
//! k_dyn inclus, par flanc) ; le poids du bumper par l'objet Acceleration. Les
//! deux sont séparés pour ne jamais compter le bumper deux fois, et la réaction
//! attendue est détaillée part par part pour le vérifier d'un coup d'œil.
//!
//! Fonction pure : elle relance le solveur sur la configuration et ne fait que
//! changer de repère et additionner.

use serde::Serialize;

use crate::bumper::{bar_mounts, BumperBarModel, BumperModel};
use crate::cluster::{
    compute_cluster, single_point_tilts, Cluster, Compartment, ImpossibleConfiguration,
    RiggingSupport, TILT_TOLERANCE_DEG,
};
use crate::settings::Settings;
use crate::speaker::RiggedSpeaker;
use crate::vector::Vec2;

/// Convention de signe de θ, écrite dans chaque export.
pub const THETA_CONVENTION: &str = "θ > 0 = l'avant du bumper (Y−) descend, l'arrière (Y+) monte ; \
     rotation autour de X, v_bumper = Rx(−θ) · v_monde";

/// Facteur dynamique affiché pour comparaison, à côté de celui des réglages.
pub const COMPARISON_K_DYN: f64 = 1.1;

/// Partage entre deux manilles au-delà duquel l'export avertit (90/10).
const MAX_PAIR_SHARE: f64 = 0.9;

/// Contrôle de moment : |M| attendu < 1 % de F × entraxe des goupilles.
const MOMENT_CHECK_RATIO: f64 = 0.01;

/// Rotation autour de X, `alpha` en radians.
pub fn rx(alpha: f64, v: [f64; 3]) -> [f64; 3] {
    let (s, c) = alpha.sin_cos();
    [v[0], c * v[1] - s * v[2], s * v[1] + c * v[2]]
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn neg(a: [f64; 3]) -> [f64; 3] {
    [-a[0], -a[1], -a[2]]
}

fn scale(a: [f64; 3], k: f64) -> [f64; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn norm(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// Charge d'une barre de liaison, par flanc, repère CAO : ce que l'enceinte
/// du haut exerce sur la barre par ses alésages.
///
/// * barre avant (bielle) : 1 alésage, la charnière haute du caisson. Élément
///   à deux forces : l'effort est le même qu'au pion du bumper, et sa ligne
///   d'action passe par les deux alésages — aucun moment ;
/// * barre arrière : 2 alésages (ancrage + verrou), effort et moment ramenés
///   au milieu des deux. C'est l'encastrement qui tient l'assiette.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BarLoad {
    /// `pivot_bar_r`, `pivot_bar_l`, `orientation_bar_r`, `orientation_bar_l`
    /// — droite (+X), gauche (−X).
    pub name: &'static str,
    /// Named Selection : `bar_pivot_x_bore` ou `bar_orient_x_bores`.
    pub scoping: String,
    /// Point de référence du Remote Point : centre de l'alésage (avant),
    /// milieu des deux alésages (arrière).
    pub ref_point: [f64; 3],
    /// Centres des alésages, pour contrôle.
    pub bores: Vec<[f64; 3]>,
    pub force_n: [f64; 3],
    /// Au point de référence. Nul pour les barres avant.
    pub moment_nmm: [f64; 3],
}

/// Un point d'accroche exporté : trou de manille du bumper ou trou de barre.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnsysHole {
    /// Numéro à partir de 1 dans l'ordre déclaré (1 à 6 pour le bumper, avant
    /// → arrière ; 1 à 21 pour la barre).
    pub number: usize,
    pub label: String,
    /// Named Selection Ansys : `shackle_pin_n` ou `bar_hole_k`.
    pub scoping: String,
    pub pos_mm: [f64; 3],
    /// Ce que la manille exerce sur le bumper, N, repère CAO.
    pub force_n: [f64; 3],
    /// Charge statique (sans k_dyn), kg, et charge maximale d'utilisation.
    pub static_load_kg: f64,
    pub wll_kg: Option<f64>,
}

/// Ce qu'Ansys doit afficher à la manille fixe : effort exercé par le support
/// sur le bumper (+Z = vers le haut), décomposé pour repérer un poids compté
/// deux fois ou oublié.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpectedReaction {
    pub cluster: [f64; 3],
    pub bumper: [f64; 3],
    /// Part de la barre de déport, quand on accroche par elle.
    pub bar: Option<[f64; 3]>,
    /// Part reprise par la seconde manille (2 points), retranchée.
    pub second_shackle: Option<[f64; 3]>,
    pub total: [f64; 3],
    pub total_n: f64,
    /// Moment de réaction attendu au centre du trou fixe, N·mm : ≈ 0.
    pub moment: [f64; 3],
    /// Seuil du contrôle de moment : 1 % de |F| × entraxe des goupilles.
    pub moment_tolerance_nmm: f64,
}

/// Résidus de l'équilibre du bumper, repère CAO, autour du trou fixe.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Residuals {
    pub sum_f: [f64; 3],
    pub sum_m: [f64; 3],
}

/// Même cas à un autre facteur dynamique. L'assiette n'en dépend pas : tous
/// les efforts sont proportionnels à k_dyn.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KDynComparison {
    pub k_dyn: f64,
    pub reaction_total: [f64; 3],
    pub reaction_total_n: f64,
    pub acceleration: [f64; 3],
}

/// Un trou qui approche l'assiette visée.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TiltOption {
    pub label: String,
    pub hole_number: usize,
    pub tilt_deg: f64,
    pub error_deg: f64,
    pub within_tolerance: bool,
}

/// Une ligne du tableau des objets Ansys.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnsysObjectRow {
    pub object: String,
    pub ansys_type: String,
    pub scoping: String,
    pub position_mm: Option<[f64; 3]>,
    /// Composantes à saisir (N ou mm/s², voir `unit`). `None` : rien à saisir
    /// ou valeur décrite dans `note`.
    pub components: Option<[f64; 3]>,
    pub unit: Option<&'static str>,
    /// Moment à saisir, N·mm (barres arrière seulement).
    pub moment_nmm: Option<[f64; 3]>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnsysLoadCase {
    pub config: String,
    pub k_dyn: f64,
    pub theta_deg: f64,
    /// Sens de θ en clair, pour relire le JSON sans la spec.
    pub theta_convention: &'static str,
    /// Bumper (trous de manille) ou barre de déport.
    pub support: RiggingSupport,
    pub bar_mount_label: Option<String>,
    pub fixed_hole: AnsysHole,
    /// Seconde manille, à 2 points : exportée en Remote Force.
    pub forced_hole: Option<AnsysHole>,
    /// Ordre : pivot_r, pivot_l, orientation_r, orientation_l.
    pub bar_loads: [BarLoad; 4],
    pub bumper_mass_kg: f64,
    pub bumper_cg_mm: [f64; 3],
    /// Barre de déport montée : masse et CG, repère CAO. 0 / `None` sinon.
    pub bar_mass_kg: f64,
    pub bar_cg_mm: Option<[f64; 3]>,
    /// Valeur à saisir dans l'objet Acceleration, mm/s² : l'accélération
    /// imposée au repère, donc **vers le haut** pour une pesanteur vers le bas.
    pub acceleration: [f64; 3],
    pub expected_reaction: ExpectedReaction,
    pub comparison: KDynComparison,
    pub residuals: Residuals,
    pub objects: Vec<AnsysObjectRow>,
    pub checklist: Vec<String>,
    /// Assiette visée seulement : trous triés par écart à la cible.
    pub tilt_options: Vec<TiltOption>,
    pub warnings: Vec<String>,
}

fn impossible(reason: impl Into<String>) -> ImpossibleConfiguration {
    ImpossibleConfiguration {
        reason: reason.into(),
    }
}

/// Construit le cas de charge Ansys de la configuration courante.
pub fn ansys_export(
    speaker_models: &[RiggedSpeaker],
    cluster: &Cluster,
    settings: &Settings,
    bumper: &BumperModel,
    bumper_bars: &[BumperBarModel],
) -> Result<AnsysLoadCase, ImpossibleConfiguration> {
    if cluster.compartment != Compartment::Flown {
        return Err(impossible(
            "Export Ansys : vol seulement — le stack n'est pas traité.",
        ));
    }
    let Some(cad) = bumper.cad.as_ref() else {
        return Err(impossible(format!(
            "Export Ansys : le bumper « {} » ne déclare ni masse ni repère CAO.",
            bumper.name
        )));
    };
    let result = compute_cluster(speaker_models, cluster, settings, bumper, bumper_bars)?;
    let bv = &result.bumper_view;
    let rigging = bv
        .rigging
        .as_ref()
        .ok_or_else(|| impossible("Export Ansys : aucun point d'accroche retenu."))?;
    let top_model = speaker_models
        .iter()
        .find(|m| m.id == cluster.speaker_model_ids[0])
        .ok_or_else(|| impossible("Enceinte du haut introuvable."))?;
    let half_height = bumper.bottom_in_speaker(top_model.mechanical.height / 2.0);

    let k_dyn = settings.dynamic_factor;
    let g = settings.gravity;
    let top = result.speakers[0];
    let theta = top.phi;

    // Monde (plan x arrière / y haut, plongé en Y/Z) → repère bumper, puis CAO.
    let world = |v: Vec2| [0.0, v.x, v.y];
    let vec_cad = |v: Vec2| rx(-theta, world(v));
    let point_cad = |p: Vec2| {
        let local = rx(-theta, world(p - top.o));
        // Repère enceinte du haut → repère bumper (origine au dessous).
        cad.to_cad(Vec2::new(local[1], local[2] - half_height))
    };

    let mut warnings = Vec::new();

    // Efforts par flanc aux pions du bumper, déjà dans le sens « sur le
    // bumper » : ce sont eux que les barres transmettent.
    let (Some(pf), Some(pp), Some(low), Some(of), Some(op), Some(anchor), Some(latch)) = (
        bv.pivot_force_global,
        bv.pivot_point_global,
        bv.pivot_low_point_global,
        bv.orientation_force_global,
        bv.orientation_point_global,
        bv.pair_anchor_hole_global,
        bv.pair_latch_hole_global,
    ) else {
        return Err(impossible("Export Ansys : efforts de barre absents."));
    };
    let flank_x = cad.pin_flank_x_mm.unwrap_or(0.0);
    if cad.pin_flank_x_mm.is_none() {
        warnings.push(
            "Écartement des flancs non relevé : barres exportées à X = 0 (sans effet sur ΣF \
             ni sur le moment autour de X, flancs symétriques)."
                .to_string(),
        );
    }
    let at_flank = |p: [f64; 3], x: f64| [x, p[1], p[2]];
    let (front_p, rear_p) = (point_cad(pp), point_cad(op));
    let (front_f, rear_f) = (vec_cad(pf), vec_cad(of));
    // Barre avant : même effort, déplacé le long de sa propre ligne d'action.
    let low_bore = point_cad(low);
    // Barre arrière : l'effort arrive au trou haut ; ramené au milieu de la
    // paire, il s'accompagne du moment (trou haut − milieu) × F.
    let (anchor_bore, latch_bore) = (point_cad(anchor), point_cad(latch));
    let mid = scale(add(anchor_bore, latch_bore), 0.5);
    let rear_m = cross(sub(rear_p, mid), rear_f);
    let bar = |name: &'static str, side: &str, x: f64, front: bool| {
        if front {
            BarLoad {
                name,
                scoping: format!("bar_pivot_{side}_bore"),
                ref_point: at_flank(low_bore, x),
                bores: vec![at_flank(low_bore, x)],
                force_n: front_f,
                moment_nmm: [0.0; 3],
            }
        } else {
            BarLoad {
                name,
                scoping: format!("bar_orient_{side}_bores"),
                ref_point: at_flank(mid, x),
                bores: vec![at_flank(anchor_bore, x), at_flank(latch_bore, x)],
                force_n: rear_f,
                moment_nmm: rear_m,
            }
        }
    };
    let bar_loads = [
        bar("pivot_bar_r", "r", flank_x, true),
        bar("pivot_bar_l", "l", -flank_x, true),
        bar("orientation_bar_r", "r", flank_x, false),
        bar("orientation_bar_l", "l", -flank_x, false),
    ];

    // Poids propre : accélération imposée au repère = −k_dyn · g_bumper, avec
    // g_bumper = Rx(−θ)·(0, 0, −g).
    let g_mm = g * 1000.0;
    let acceleration = scale(rx(-theta, [0.0, 0.0, -g_mm]), -k_dyn);
    let bumper_weight = scale(rx(-theta, [0.0, 0.0, -1.0]), cad.mass_kg * g * k_dyn);

    // Points d'accroche : le plus chargé est fixe, l'autre devient une force.
    let is_bar = rigging.support == RiggingSupport::Bar;
    let scoping = |n: usize| {
        if is_bar {
            format!("bar_hole_{n}")
        } else {
            format!("shackle_pin_{n}")
        }
    };
    let mut holes: Vec<AnsysHole> = rigging
        .points
        .iter()
        .map(|p| {
            // À un point, la manille tire selon l'effort de support (incliné
            // avec un pull-back) ; à deux, les chaînes sont verticales.
            let force = if rigging.points.len() == 1 {
                bv.support_force_global
            } else {
                Vec2::new(0.0, p.tension_n)
            };
            AnsysHole {
                number: p.hole_number,
                label: p.label.clone(),
                scoping: scoping(p.hole_number),
                pos_mm: point_cad(p.point_global),
                force_n: vec_cad(force),
                static_load_kg: force.norm() / (g * k_dyn),
                wll_kg: p.wll_kg,
            }
        })
        .collect();
    holes.sort_by(|a, b| norm(b.force_n).total_cmp(&norm(a.force_n)));
    let mut holes = holes.into_iter();
    let fixed_hole = holes.next().ok_or_else(|| impossible("Aucun point d'accroche."))?;
    let forced_hole = holes.next();

    // Réaction attendue, part par part : l'opposé de chaque charge appliquée.
    let pins_sum = bar_loads.iter().fold([0.0; 3], |acc, b| add(acc, b.force_n));
    let part_cluster = neg(pins_sum);
    let part_bumper = neg(bumper_weight);
    // Barre de déport montée : son poids, à son CG dans la position du montage.
    let bar_model = bumper.bar(bumper_bars);
    let bar_mass = match (rigging.bar_mount_index, bar_model) {
        (Some(i), Some(b)) => b.mass.map(|m| {
            let mount = bar_mounts(&bumper.rigging, &b.geometry)[i];
            let cg = cad.to_cad(mount.to_bumper(m.cg_mm));
            let weight = scale(rx(-theta, [0.0, 0.0, -1.0]), m.mass_kg * g * k_dyn);
            (m.mass_kg, cg, weight)
        }),
        _ => None,
    };
    let part_bar = bar_mass.map(|(_, _, w)| neg(w));
    let part_second = forced_hole.as_ref().map(|h| neg(h.force_n));
    let total = add(
        add(add(part_cluster, part_bumper), part_second.unwrap_or([0.0; 3])),
        part_bar.unwrap_or([0.0; 3]),
    );

    // Résidus : la réaction du solveur au trou fixe plus toutes les charges,
    // forces et moments autour du centre du trou fixe.
    let s = fixed_hole.pos_mm;
    let mut sum_f = add(fixed_hole.force_n, add(pins_sum, bumper_weight));
    let mut sum_m = [0.0; 3];
    for b in &bar_loads {
        sum_m = add(sum_m, add(cross(sub(b.ref_point, s), b.force_n), b.moment_nmm));
    }
    sum_m = add(sum_m, cross(sub(cad.cg_mm, s), bumper_weight));
    if let Some((_, cg, w)) = bar_mass {
        sum_f = add(sum_f, w);
        sum_m = add(sum_m, cross(sub(cg, s), w));
    }
    if let Some(h) = &forced_hole {
        sum_f = add(sum_f, h.force_n);
        sum_m = add(sum_m, cross(sub(h.pos_mm, s), h.force_n));
    }
    let pin_span = norm(sub(rear_p, front_p));
    let expected_reaction = ExpectedReaction {
        cluster: part_cluster,
        bumper: part_bumper,
        bar: part_bar,
        second_shackle: part_second,
        total,
        total_n: norm(total),
        moment: neg(sum_m),
        moment_tolerance_nmm: MOMENT_CHECK_RATIO * norm(total) * pin_span,
    };
    let ratio = COMPARISON_K_DYN / k_dyn;
    let comparison = KDynComparison {
        k_dyn: COMPARISON_K_DYN,
        reaction_total: scale(total, ratio),
        reaction_total_n: norm(total) * ratio,
        acceleration: scale(acceleration, ratio),
    };

    // Avertissements.
    if !cad.verified {
        warnings.push(
            "Repère CAO provisoire : décalage Z non vérifié contre les repères « shackle n \
             origin » du modèle Ansys. Les positions Z sont à confirmer."
                .to_string(),
        );
    }
    if let Some(second) = &forced_hole {
        let (a, b) = (norm(fixed_hole.force_n), norm(second.force_n));
        if a / (a + b) > MAX_PAIR_SHARE {
            warnings.push(format!(
                "Partage déséquilibré entre les deux manilles : {:.0} / {:.0} (au-delà de 90/10).",
                100.0 * a / (a + b),
                100.0 * b / (a + b)
            ));
        }
    }
    for h in std::iter::once(&fixed_hole).chain(forced_hole.as_ref()) {
        match h.wll_kg {
            None => warnings.push(format!("{} : CMU non renseignée, sa charge n'est pas vérifiée.", h.label)),
            Some(wll) if h.static_load_kg > wll => warnings.push(format!(
                "{} : charge statique {:.0} kg au-delà de la CMU de {wll:.0} kg.",
                h.label, h.static_load_kg
            )),
            Some(_) => {}
        }
    }
    if is_bar && bar_mass.is_none() {
        warnings.push(
            "Barre de déport : masse et CG non relevés, son poids n'est compté ni dans \
             l'assiette ni dans la réaction attendue."
                .to_string(),
        );
    }
    if result.pull_back_tension_n > 0.0 {
        warnings.push(format!(
            "Pull-back de {:.0} N : il agit sur la grappe et se retrouve déjà dans les \
             efforts de barres — rien de plus à saisir côté bumper.",
            result.pull_back_tension_n
        ));
    }

    let objects = object_rows(&fixed_hole, forced_hole.as_ref(), &bar_loads, acceleration, is_bar);
    let checklist = checklist();

    let tilt_options = match cluster.imposed_tilt {
        Some(target) => {
            let mut options: Vec<TiltOption> =
                single_point_tilts(speaker_models, cluster, bumper, bumper_bars)?
                    .into_iter()
                    .map(|h| TiltOption {
                        label: h.label,
                        hole_number: h.hole_number,
                        tilt_deg: h.tilt_deg,
                        error_deg: h.tilt_deg - target,
                        within_tolerance: (h.tilt_deg - target).abs() <= TILT_TOLERANCE_DEG,
                    })
                    .collect();
            options.sort_by(|a, b| a.error_deg.abs().total_cmp(&b.error_deg.abs()));
            options
        }
        None => Vec::new(),
    };

    Ok(AnsysLoadCase {
        config: cluster.name.clone(),
        k_dyn,
        theta_deg: theta.to_degrees(),
        theta_convention: THETA_CONVENTION,
        support: rigging.support,
        bar_mount_label: rigging
            .bar_mount_index
            .map(|i| rigging.bar_mounts[i].label.clone()),
        fixed_hole,
        forced_hole,
        bar_loads,
        bumper_mass_kg: cad.mass_kg,
        bumper_cg_mm: cad.cg_mm,
        bar_mass_kg: bar_mass.map_or(0.0, |(m, _, _)| m),
        bar_cg_mm: bar_mass.map(|(_, cg, _)| cg),
        acceleration,
        expected_reaction,
        comparison,
        residuals: Residuals { sum_f, sum_m },
        objects,
        checklist,
        tilt_options,
        warnings,
    })
}

fn object_rows(
    fixed: &AnsysHole,
    forced: Option<&AnsysHole>,
    bars: &[BarLoad; 4],
    acceleration: [f64; 3],
    is_bar: bool,
) -> Vec<AnsysObjectRow> {
    let mut rows = vec![AnsysObjectRow {
        object: if is_bar {
            format!("Trou de levage {}", fixed.number)
        } else {
            format!("Manille fixe (trou {})", fixed.number)
        },
        ansys_type: "Remote Displacement, 6 DDL bloqués".into(),
        scoping: fixed.scoping.clone(),
        position_mm: Some(fixed.pos_mm),
        components: None,
        unit: None,
        moment_nmm: None,
        note: Some("0".into()),
    }];
    if let Some(h) = forced {
        rows.push(AnsysObjectRow {
            object: format!("Seconde manille (trou {})", h.number),
            ansys_type: "Remote Force, Behavior Deformable".into(),
            scoping: h.scoping.clone(),
            position_mm: Some(h.pos_mm),
            components: Some(h.force_n),
            unit: Some("N"),
                moment_nmm: None,
                note: None,
        });
    }
    for b in bars {
        let rear = b.bores.len() > 1;
        rows.push(AnsysObjectRow {
            object: b.name.into(),
            ansys_type: if rear {
                "Remote Point Deformable + Remote Force + Moment".into()
            } else {
                "Remote Point Deformable + Remote Force".into()
            },
            scoping: b.scoping.clone(),
            position_mm: Some(b.ref_point),
            components: Some(b.force_n),
            unit: Some("N"),
            moment_nmm: rear.then_some(b.moment_nmm),
            note: Some(if rear {
                "par flanc, milieu des 2 alésages".into()
            } else {
                "par flanc, centre de l'alésage".into()
            }),
        });
    }
    rows.push(AnsysObjectRow {
        object: "pins_holder".into(),
        ansys_type: "Remote Displacement (UX, ROTX bloqués)".into(),
        scoping: "inchangé".into(),
        position_mm: None,
        components: None,
        unit: None,
        moment_nmm: None,
        note: Some("inchangé".into()),
    });
    rows.push(AnsysObjectRow {
        object: "Gravité".into(),
        ansys_type: "Acceleration, Define By Components".into(),
        scoping: if is_bar {
            "Tout le modèle, barre comprise".into()
        } else {
            "Tout le modèle".into()
        },
        position_mm: None,
        components: Some(acceleration),
        unit: Some("mm/s²"),
        moment_nmm: None,
        note: None,
    });
    rows
}

fn checklist() -> Vec<String> {
    // Le modèle Ansys est monté par script : la check-list manuelle n'a plus
    // lieu d'être. `objects` reste comme récapitulatif lisible.
    vec!["Modèle monté par sa303_ansys (3_cas_de_charge.py) : déposer ce fichier dans cases/".into()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rx_matches_the_spec_matrix() {
        let a = 0.3_f64;
        let v = rx(a, [1.0, 2.0, 3.0]);
        assert!((v[0] - 1.0).abs() < 1e-12);
        assert!((v[1] - (a.cos() * 2.0 - a.sin() * 3.0)).abs() < 1e-12);
        assert!((v[2] - (a.sin() * 2.0 + a.cos() * 3.0)).abs() < 1e-12);
    }

    /// θ > 0 quand l'avant descend : l'arrière (Y+) monte, donc la pesanteur
    /// vue du bumper tire vers l'avant (Y−), et l'accélération à saisir vers
    /// l'arrière.
    #[test]
    fn positive_theta_tilts_gravity_toward_the_front() {
        let g = rx(-0.1, [0.0, 0.0, -1.0]);
        assert!(g[1] < 0.0 && g[2] < 0.0);
    }
}
