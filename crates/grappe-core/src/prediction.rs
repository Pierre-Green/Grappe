//! Le pont entre la statique et le son : pose les grappes et les enceintes d'un projet
//! dans la salle. La position des boîtes et les charges viennent du solveur de rigging,
//! les niveaux de `grappe_acoustics` : rien n'est recalculé ici.
//!
//! Repère de grappe (2D, mm, `x` vers l'arrière) → repère de la salle (m, `x` vers le
//! public) : la conversion est faite une seule fois, dans `place_array`.

use crate::cabinet::CabinetModel;
use crate::layers;
use crate::scene::{PlacedArray, PlacedCabinet, Scene};
use crate::shape::ShapeLibrary;
use crate::speaker::SpeakerModel;
use glam::DVec3;
use grappe_acoustics::reflection::Reflector;
use grappe_acoustics::scene::{AimedTarget, PlacedSystem, PlayingModel};
use grappe_acoustics::sheet::CabinetKind;
use grappe_acoustics::waves::{Solid, Waves};
use grappe_acoustics::source::{Pattern, PlacedSource};
use grappe_acoustics::{BalloonLibrary, Balloons, BandSelection, FilterSet, LevelMaps, Material, Reflections, SoundScene, TargetGroup};
use grappe_rigging::bumper::{BumperBarModel, BumperModel};
use grappe_rigging::checks::ClusterChecks;
use grappe_rigging::cluster::{Cluster, Compartment};
use grappe_rigging::compute_cluster;
use grappe_rigging::settings::Settings;
use grappe_rigging::speaker::{speaker_outline, RiggedSpeaker};
use grappe_rigging::vector::Vec2;
use serde::Serialize;
use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

/// Catalogues nécessaires pour résoudre une scène.
pub struct PredictionContext<'a> {
    pub clusters: &'a [Cluster],
    pub speakers: &'a [SpeakerModel],
    pub bumpers: &'a [BumperModel],
    pub bumper_bars: &'a [BumperBarModel],
    pub settings: &'a Settings,
    pub targets: &'a [TargetGroup],
    pub cabinets: &'a [CabinetModel],
    pub balloons: &'a BalloonLibrary,
    pub materials: &'a [Material],
    /// Les formes des objets qui ont un matériau.
    pub shapes: &'a ShapeLibrary,
    /// Le grave de ce projet, déjà calculé comme une onde.
    pub waves: Option<Arc<Waves>>,
}

impl<'a> PredictionContext<'a> {
    fn balloons(&self, speaker_id: &str) -> Result<&'a Balloons, String> {
        self.balloons.speakers.get(speaker_id).ok_or_else(|| "son ballon manque".into())
    }
}

/// Une enceinte à dessiner : quatre coins du flanc gauche puis quatre du flanc
/// droit (même ordre que `speaker_outline`), et son axe.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoxView {
    pub name: String,
    pub model_id: String,
    /// Origine de son repère, au centre de la caisse : là se pose son modèle 3D.
    pub center: DVec3,
    pub up: DVec3,
    pub corners: [DVec3; 8],
    pub origin: DVec3,
    pub axis: DVec3,
    /// Un sub ne vise rien : son axe ne se dessine pas.
    pub sub: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrayView {
    pub id: String,
    pub boxes: Vec<BoxView>,
    /// Silhouette du bumper, extrudée comme une enceinte.
    pub bumper: Option<[DVec3; 8]>,
    /// Altitude du dessous du bumper réellement utilisée, m.
    pub bumper_height: Option<f64>,
    /// Ce que porte la structure, pour ne pas avoir à ouvrir le détail.
    pub loads: Option<ArrayLoads>,
    /// Pourquoi la grappe n'a pas pu être placée. Les autres restent calculées.
    pub error: Option<String>,
}

/// Bilan des charges d'une grappe : le même calcul que la vue détaillée.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrayLoads {
    pub compartment: Compartment,
    /// Enceintes, bumper et barre comptés par le solveur, kg.
    pub mass_kg: f64,
    /// Points de levage ; vide pour un stack.
    pub hoists: Vec<Hoist>,
    /// Pire taux de travail, jonctions et accrochage du bumper ; 1 = limite.
    pub utilization_worst: f64,
    /// La pièce qui atteint ce taux.
    pub governing: String,
    /// Pièces aux cotes de départ, jamais relues.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub to_confirm: Vec<String>,
    /// Enceintes sans goupilles ni tôles déclarées : leurs assemblages ne sont pas vérifiés.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub without_hardware: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hoist {
    pub label: String,
    pub point: DVec3,
    /// Poids × k_dyn, comme les autres efforts, N.
    pub tension_n: f64,
    /// La même, en kg.
    pub load_kg: f64,
    /// `None` pour le pull-back : aucune charge maximale n'est déclarée.
    pub wll_kg: Option<f64>,
    pub overloaded: bool,
}

/// Ce qu'on règle sur le processeur pour une caisse d'un montage, tout compris.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubDrive {
    pub delay_ms: f64,
    pub gain_db: f64,
    pub inverted: bool,
    /// Tournée vers l'arrière.
    pub reversed: bool,
}

/// Une enceinte posée à dessiner, ou les caisses d'un montage de subs.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CabinetView {
    pub id: String,
    pub boxes: Vec<BoxView>,
    /// Une par caisse d'un montage ; vide pour une enceinte seule.
    pub drives: Vec<SubDrive>,
    /// Un montage calculé, mais impossible à poser tel quel.
    pub warning: Option<String>,
    pub error: Option<String>,
}

/// Une scène posée : ce qu'on dessine, et ce que la prédiction calcule.
pub struct Resolved<'a> {
    pub arrays: Vec<ArrayView>,
    pub cabinets: Vec<CabinetView>,
    pub sound: SoundScene<'a>,
}

/// Les cartes de niveau, avec les volumes et les charges de ce qui joue.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PredictionResult {
    pub arrays: Vec<ArrayView>,
    pub cabinets: Vec<CabinetView>,
    #[serde(flatten)]
    pub maps: LevelMaps,
}

/// Gain linéaire, négatif si la polarité est inversée.
fn drive(gain_db: f64, inverted: bool) -> f64 {
    let gain = 10f64.powf(gain_db / 20.0);
    if inverted { -gain } else { gain }
}

/// Résout une grappe et la pose dans la scène.
fn place_array<'a>(
    array: &PlacedArray,
    rigged: &[RiggedSpeaker],
    ctx: &PredictionContext<'a>,
) -> Result<(ArrayView, Vec<PlacedSource<'a>>), String> {
    let mut cluster = ctx
        .clusters
        .iter()
        .find(|c| c.id == array.cluster_id)
        .cloned()
        .ok_or("grappe introuvable : elle a été supprimée")?;
    if let Some(h) = array.bumper_height {
        cluster.bumper_height = h * 1000.0;
    }
    let bumper = ctx
        .bumpers
        .iter()
        .find(|b| b.id == cluster.bumper_model_id)
        .ok_or("bumper introuvable")?;
    let result = compute_cluster(rigged, &cluster, ctx.settings, bumper, ctx.bumper_bars)
        .map_err(|e| e.reason)?;

    let (sa, ca) = array.azimuth_deg.to_radians().sin_cos();
    let ahead = DVec3::new(ca, sa, 0.0);
    let left = DVec3::new(-sa, ca, 0.0);
    let pivot = result.speakers[0].o.x;
    // Repère de grappe (mm, x vers l'arrière) → scène (m, x vers le public).
    let to_scene = |p: Vec2| {
        DVec3::new(array.x, array.y, 0.0) - ahead * ((p.x - pivot) / 1000.0)
            + DVec3::Z * ((p.y + result.elevation.offset_mm) / 1000.0)
    };
    let extrude = |outline: [Vec2; 4], width_mm: f64| {
        let half = left * (width_mm / 2000.0);
        std::array::from_fn(|i| to_scene(outline[i % 4]) + if i < 4 { half } else { -half })
    };

    let (gain, delay_s) = (drive(array.gain_db, array.inverted), array.delay_ms / 1000.0);
    let mut width = 0.0f64;
    let mut boxes = Vec::new();
    let mut sources = Vec::new();
    for ((s, id), name) in result
        .speakers
        .iter()
        .zip(&cluster.speaker_model_ids)
        .zip(&result.speaker_names)
    {
        let model = ctx.speakers.iter().find(|m| &m.id == id).ok_or("enceinte introuvable")?;
        let outline = s.outline.map(|p| s.o + p.rotate(s.phi));
        let origin = to_scene((outline[0] + outline[3]) * 0.5);
        let (sp, cp) = s.phi.sin_cos();
        let forward = ahead * cp - DVec3::Z * sp;
        let up = ahead * sp + DVec3::Z * cp;
        let (pattern, band_hz) =
            Pattern::from_speaker(&model.acoustics).map_err(|e| format!("{name} : {e}"))?;
        boxes.push(BoxView {
            name: name.clone(),
            model_id: id.clone(),
            center: to_scene(s.o),
            up,
            corners: extrude(outline, model.width),
            origin,
            axis: forward,
            sub: pattern == Pattern::Omni,
        });
        let balloons = ctx.balloons(id).map_err(|e| format!("{name} : {e}"))?;
        sources.push(PlacedSource { origin, center: to_scene(s.o), forward, up, balloons, pattern, gain, delay_s, band_hz });
        width = width.max(model.width);
    }
    let mut hoists: Vec<Hoist> = result
        .bumper_view
        .rigging
        .iter()
        .flat_map(|r| &r.points)
        .map(|p| Hoist {
            label: p.label.clone(),
            point: to_scene(p.point_global),
            tension_n: p.tension_n,
            load_kg: p.load_kg,
            wll_kg: p.wll_kg,
            overloaded: p.overloaded,
        })
        .collect();
    if let Some(p) = result.pull_back_point_global.filter(|_| result.pull_back_tension_n > 0.0) {
        hoists.push(Hoist {
            label: "Pull-back".into(),
            point: to_scene(p),
            tension_n: result.pull_back_tension_n,
            load_kg: result.pull_back_tension_n / ctx.settings.gravity,
            wll_kg: None,
            overloaded: false,
        });
    }
    let checks = ClusterChecks::of(&result, ctx.settings.safety_factor);
    let loads = ArrayLoads {
        compartment: cluster.compartment,
        mass_kg: result.total_mass_kg + result.bumper_mass_kg + result.bar_mass_kg,
        hoists,
        utilization_worst: checks.utilization_worst,
        governing: checks.governing,
        to_confirm: result.to_confirm.clone(),
        without_hardware: result.without_hardware.clone(),
    };
    Ok((
        ArrayView {
            id: array.id.clone(),
            boxes,
            bumper: Some(extrude(result.bumper_view.outline_global, result.bumper_view.width_mm.unwrap_or(width))),
            bumper_height: Some(result.elevation.bumper_bottom_mm / 1000.0),
            loads: Some(loads),
            error: None,
        },
        sources,
    ))
}

/// Ce qu'il faut d'une fiche pour poser l'enceinte seule.
struct Loose<'a> {
    name: &'a str,
    width_mm: f64,
    /// Flanc, mm : vers l'avant et vers le haut, dans l'ordre de `speaker_outline`.
    side: [(f64, f64); 4],
    pattern: Pattern,
    band_hz: Option<[f64; 2]>,
}

/// Cherche un sub ou une point source, puis une enceinte de grappe : une line
/// source ou une CCA se pose aussi seule.
fn loose<'a>(id: &str, ctx: &PredictionContext<'a>) -> Result<Loose<'a>, String> {
    if let Some(m) = ctx.cabinets.iter().find(|m| m.id == id) {
        m.check()?;
        let (d, h) = (m.depth / 2.0, m.height / 2.0);
        return Ok(Loose {
            name: &m.name,
            width_mm: m.width,
            side: [(d, h), (-d, h), (-d, -h), (d, -h)],
            pattern: Pattern::direct(m.kind, m.coverage_horizontal_deg, m.coverage_vertical_deg),
            band_hz: Some(m.band_hz),
        });
    }
    let m = ctx
        .speakers
        .iter()
        .find(|m| m.id == id)
        .ok_or("enceinte introuvable : elle a été supprimée de la bibliothèque")?;
    let (pattern, band_hz) = Pattern::from_speaker(&m.acoustics)?;
    let side = speaker_outline(&m.mechanical).map(|p| (-p.x, p.y));
    Ok(Loose { name: &m.name, width_mm: m.width, side, pattern, band_hz })
}

/// Pose une enceinte, ou toutes les caisses de son montage.
fn place_cabinet<'a>(
    placed: &PlacedCabinet,
    speed: f64,
    ctx: &PredictionContext<'a>,
) -> Result<(CabinetView, Vec<PlacedSource<'a>>), String> {
    let model = loose(&placed.model_id, ctx)?;
    let balloons = ctx.balloons(&placed.model_id)?;
    let id = placed.id.clone();
    let Some(setup) = placed.setup else {
        let (body, source) = place_box(placed, &model, balloons);
        return Ok((CabinetView { id, boxes: vec![body], ..Default::default() }, vec![source]));
    };
    if model.pattern != Pattern::Omni {
        return Err("seuls des subs se posent en montage".into());
    }
    let span = |of: fn(&(f64, f64)) -> f64| {
        let (low, high) = model.side.iter().map(of).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
        (high - low) / 1000.0
    };
    // Retournée sur place, une caisse a sa face avant aussi loin derrière son centre
    // qu'elle était devant.
    let turned_m = (model.side[0].0 + model.side[3].0) / 1000.0;
    let (sa, ca) = placed.azimuth_deg.to_radians().sin_cos();
    let mut view = CabinetView { id, warning: setup.overlap(model.width_mm / 1000.0, span(|p| p.0)), ..Default::default() };
    let mut sources = Vec::new();
    for at in setup.places(turned_m, speed)? {
        let one = PlacedCabinet {
            x: placed.x + at.ahead_m * ca - at.left_m * sa,
            y: placed.y + at.ahead_m * sa + at.left_m * ca,
            z: placed.z + at.level as f64 * span(|p| p.1),
            azimuth_deg: placed.azimuth_deg + at.turn_deg + if at.reversed { 180.0 } else { 0.0 },
            tilt_deg: 0.0,
            gain_db: placed.gain_db + at.gain_db,
            delay_ms: placed.delay_ms + at.delay_s * 1000.0,
            inverted: placed.inverted != at.inverted,
            ..placed.clone()
        };
        let (body, source) = place_box(&one, &model, balloons);
        view.boxes.push(body);
        view.drives.push(SubDrive { delay_ms: one.delay_ms, gain_db: one.gain_db, inverted: one.inverted, reversed: at.reversed });
        sources.push(source);
    }
    Ok((view, sources))
}

/// Pose une caisse : `z` est l'altitude de son dessous, à plat.
fn place_box<'a>(placed: &PlacedCabinet, model: &Loose, balloons: &'a Balloons) -> (BoxView, PlacedSource<'a>) {
    let (sa, ca) = placed.azimuth_deg.to_radians().sin_cos();
    let (st, ct) = placed.tilt_deg.to_radians().sin_cos();
    let ahead = DVec3::new(ca, sa, 0.0);
    let left = DVec3::new(-sa, ca, 0.0);
    let forward = ahead * ct - DVec3::Z * st;
    let up = ahead * st + DVec3::Z * ct;
    let lowest = model.side.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let center = DVec3::new(placed.x, placed.y, placed.z - lowest / 1000.0);
    let corners: [DVec3; 8] = std::array::from_fn(|i| {
        let (f, u) = model.side[i % 4];
        let half = if i < 4 { model.width_mm } else { -model.width_mm } / 2.0;
        center + (forward * f + up * u + left * half) / 1000.0
    });
    let origin = (corners[0] + corners[3] + corners[4] + corners[7]) / 4.0;
    let source = PlacedSource {
        origin,
        center,
        forward,
        up,
        balloons,
        pattern: model.pattern,
        gain: drive(placed.gain_db, placed.inverted),
        delay_s: placed.delay_ms / 1000.0,
        band_hz: model.band_hz,
    };
    let model_id = placed.model_id.clone();
    (BoxView { name: model.name.into(), model_id, center, up, corners, origin, axis: forward, sub: source.is_sub() }, source)
}

/// Ce qui renvoie le son : le sol, et les objets qui ont un matériau. Ce qui manque est dit
/// dans `problems`.
fn reflections<'a>(scene: &Scene, muted: &HashSet<&str>, ctx: &PredictionContext<'a>, problems: &mut Vec<String>) -> (Reflections<'a>, Vec<Solid<'a>>) {
    let mut material = |id: &str, what: &str| {
        let found = ctx.materials.iter().find(|m| m.id == id);
        if found.is_none() {
            problems.push(format!("{what} : son matériau a été supprimé, il ne renvoie rien."));
        }
        found
    };
    let ground = scene.ground_material_id.as_ref().and_then(|id| material(id, "sol"));
    let (mut faces, mut solids, mut dropped) = (Vec::new(), Vec::new(), 0);
    for s in scene.scenery.iter().filter(|s| s.counts() && !muted.contains(s.id.as_str())) {
        let Some(material) = s.material_id.as_ref().and_then(|id| material(id, &s.name)) else { continue };
        // Une forme illisible a déjà son message.
        let Some(shape) = ctx.shapes.shapes.get(&s.id) else { continue };
        dropped += shape.dropped();
        solids.push(Solid { points: &shape.points, triangles: &shape.triangles, to_room: shape.to_room(s), material, wall_mm: s.wall_mm });
        faces.extend(shape.placed(s).into_iter().map(|f| Reflector { face: Some(f), material }));
    }
    let mut out = Reflections::new(ground, faces);
    out.dropped += dropped;
    (out, solids)
}

/// Les modèles qui jouent.
fn playing<'a>(scene: &Scene, muted: &HashSet<&str>, ctx: &PredictionContext<'a>) -> Vec<PlayingModel<'a>> {
    let clusters = scene.arrays.iter().filter(|a| a.enabled && !muted.contains(a.id.as_str()));
    let hung = clusters.filter_map(|a| ctx.clusters.iter().find(|c| c.id == a.cluster_id));
    let loose = scene.cabinets.iter().filter(|c| c.enabled && !muted.contains(c.id.as_str())).map(|c| c.model_id.as_str());
    let ids: BTreeSet<&str> = hung.flat_map(|c| c.speaker_model_ids.iter().map(String::as_str)).chain(loose).collect();
    let name = |id: &str| -> Option<&'a str> {
        let loose = ctx.cabinets.iter().find(|m| m.id == id).map(|m| m.name.as_str());
        loose.or_else(|| ctx.speakers.iter().find(|m| m.id == id).map(|m| m.name.as_str()))
    };
    ids.into_iter().filter_map(|id| Some(PlayingModel { name: name(id)?, balloons: ctx.balloons(id).ok()? })).collect()
}

fn is_sub(id: &str, ctx: &PredictionContext) -> bool {
    let flown = ctx.speakers.iter().find(|m| m.id == id).and_then(|m| m.acoustics.direct);
    let kind = flown.map(|d| d.kind);
    let kind = kind.or_else(|| ctx.cabinets.iter().find(|m| m.id == id).map(|m| m.kind));
    kind == Some(CabinetKind::Subwoofer)
}

/// Pose toute la scène. Une grappe ou une enceinte impossible porte son erreur,
/// les autres restent calculées.
pub fn resolve<'a>(scene: &'a Scene, ctx: &PredictionContext<'a>) -> Resolved<'a> {
    let rigged = crate::speaker::rigging(ctx.speakers);
    let muted = layers::muted(&scene.layers);
    let (mut arrays, mut cabinets) = (Vec::new(), Vec::new());
    let (mut array_systems, mut cabinet_systems) = (Vec::new(), Vec::new());
    for array in &scene.arrays {
        let (view, sources) = place_array(array, &rigged, ctx).unwrap_or_else(|e| {
            let view = ArrayView {
                id: array.id.clone(),
                boxes: Vec::new(),
                bumper: None,
                bumper_height: None,
                loads: None,
                error: Some(e),
            };
            (view, Vec::new())
        });
        let cluster = ctx.clusters.iter().find(|c| c.id == array.cluster_id);
        array_systems.push(PlacedSystem {
            id: &array.id,
            name: &array.name,
            x: array.x,
            y: array.y,
            azimuth_deg: array.azimuth_deg,
            gain_db: array.gain_db,
            matrix: array.matrix.clone(),
            enabled: array.enabled && !muted.contains(array.id.as_str()),
            has_subs: cluster.is_some_and(|c| c.speaker_model_ids.iter().any(|id| is_sub(id, ctx))),
            sources,
            corners: view.boxes.iter().flat_map(|b| b.corners).collect(),
        });
        arrays.push(view);
    }
    for placed in &scene.cabinets {
        let (view, sources) = place_cabinet(placed, scene.atmosphere.speed_of_sound(), ctx).unwrap_or_else(|e| {
            (CabinetView { id: placed.id.clone(), error: Some(e), ..Default::default() }, Vec::new())
        });
        cabinet_systems.push(PlacedSystem {
            id: &placed.id,
            name: &placed.name,
            x: placed.x,
            y: placed.y,
            azimuth_deg: placed.azimuth_deg,
            gain_db: placed.gain_db,
            matrix: placed.matrix.clone(),
            enabled: placed.enabled && !muted.contains(placed.id.as_str()),
            has_subs: is_sub(&placed.model_id, ctx),
            sources,
            corners: view.boxes.iter().flat_map(|b| b.corners).collect(),
        });
        cabinets.push(view);
    }
    let mut surfaces = Cow::Borrowed(scene.surfaces.as_slice());
    if scene.surfaces.iter().any(|s| s.enabled && muted.contains(s.id.as_str())) {
        surfaces.to_mut().iter_mut().for_each(|s| s.enabled &= !muted.contains(s.id.as_str()));
    }
    let target = scene.target.as_ref().map(|t| AimedTarget {
        settings: t.clone(),
        group: ctx.targets.iter().find(|g| g.id == t.group_id),
    });
    let mut problems = [&ctx.balloons.problems[..], &ctx.shapes.problems[..]].concat();
    let (reflections, solids) = reflections(scene, &muted, ctx, &mut problems);
    Resolved {
        arrays,
        cabinets,
        sound: SoundScene {
            name: &scene.name,
            atmosphere: scene.atmosphere,
            phase: scene.phase,
            surfaces,
            autofilter: scene.autofilter,
            target,
            reflections,
            solids,
            waves: ctx.waves.clone(),
            arrays: array_systems,
            cabinets: cabinet_systems,
            playing: playing(scene, &muted, ctx),
            problems,
        },
    }
}

/// Niveaux sur les surfaces du projet. Mêmes réglages que `grappe_acoustics::predict`.
pub fn predict(
    scene: &Scene,
    band: BandSelection,
    spacing_m: f64,
    slice_array: Option<&str>,
    filters: Option<&FilterSet>,
    ctx: &PredictionContext,
) -> Result<PredictionResult, String> {
    let Resolved { arrays, cabinets, sound } = resolve(scene, ctx);
    let maps = grappe_acoustics::predict(&sound, band, spacing_m, slice_array, filters)?;
    Ok(PredictionResult { arrays, cabinets, maps })
}
