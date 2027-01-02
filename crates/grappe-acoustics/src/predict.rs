//! De la scène au niveau en chaque point : cartes, coupe et réponse en un point.

use super::autofilter::FilterSet;
use super::field::{BandSelection, Field};
use super::scene::{Phase, PlacedSystem, SoundScene, Surface, SurfaceRole};
use super::source::PlacedSource;
use super::target::{Aim, Corridor};
use glam::DVec3;
use serde::Serialize;

/// Tiers d'octave ajoutés à la réponse quand un sub est posé.
const SUB_THIRD_OCTAVES_HZ: [f64; 6] = [31.5, 40.0, 50.0, 63.0, 80.0, 100.0];

/// Tiers d'octave de la réponse en un point (valeurs nominales).
const THIRD_OCTAVES_HZ: [f64; 21] = [
    125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0,
    2500.0, 3150.0, 4000.0, 5000.0, 6300.0, 8000.0, 10_000.0, 12_500.0,
];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelStats {
    pub min_db: f64,
    pub max_db: f64,
    /// Moyenne des niveaux en dB, pondérée par l'aire.
    pub mean_db: f64,
    /// Écart type des niveaux en dB, pondéré par l'aire : la régularité.
    pub std_db: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceLevels {
    pub id: String,
    pub columns: usize,
    pub rows: usize,
    /// `x, y, z` à plat, par lignes.
    pub points: Vec<f64>,
    /// dB, même ordre. Vide si rien ne joue.
    pub levels_db: Vec<f64>,
    pub stats: Option<LevelStats>,
    /// Ce que vise la cible de la scène ; `None` hors du public.
    pub target: Option<SurfaceTarget>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceTarget {
    /// Écart de chaque point à ce que la cible admet, dB. Vide sans grappe
    /// active.
    pub errors_db: Vec<f64>,
    /// Niveau d'écoute visé au milieu des bords avant et arrière, dB(A).
    pub edges_dba: [f64; 2],
    /// Leur moyenne quadratique, dB.
    pub error_db: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelMaps {
    pub surfaces: Vec<SurfaceLevels>,
    /// Surfaces hors du calcul : leur forme seule, sans niveau.
    pub excluded: Vec<SurfaceLevels>,
    /// Coupe verticale demandée : hors statistiques, hors référence.
    pub slice: Option<SurfaceLevels>,
    /// Niveau moyen des surfaces d'écoute : le 0 dB de l'affichage relatif.
    pub reference_db: Option<f64>,
    pub speed_of_sound: f64,
    /// Hypothèses du calcul à afficher telles quelles.
    pub assumptions: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PointResponse {
    pub frequencies_hz: Vec<f64>,
    pub levels_db: Vec<f64>,
    /// Cible au même point, dB absolus ; `None` sans cible ou hors du public.
    pub target_db: Option<Vec<f64>>,
    /// Niveau d'écoute visé en ce point, dB(A).
    pub target_level_dba: Option<f64>,
}

/// Aire représentée par chaque point, à un facteur commun près. Sans elle, un
/// trapèze compterait autant ses rangs étroits que ses rangs larges.
pub(super) fn weights(columns: usize, rows: usize, front: f64, rear: f64) -> Vec<f64> {
    let edge = |i: usize, n: usize| if i == 0 || i == n - 1 { 0.5 } else { 1.0 };
    (0..rows)
        .flat_map(|r| {
            let width = front + (rear - front) * r as f64 / (rows - 1) as f64;
            (0..columns).map(move |c| width * edge(r, rows) * edge(c, columns))
        })
        .collect()
}

fn stats(levels: &[f64], weights: &[f64]) -> LevelStats {
    let total: f64 = weights.iter().sum();
    let mean = levels.iter().zip(weights).map(|(l, w)| l * w).sum::<f64>() / total;
    let variance =
        levels.iter().zip(weights).map(|(l, w)| w * (l - mean).powi(2)).sum::<f64>() / total;
    LevelStats {
        min_db: levels.iter().copied().fold(f64::INFINITY, f64::min),
        max_db: levels.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        mean_db: mean,
        std_db: variance.sqrt(),
    }
}

/// Une phrase par enceinte dont les ballons sont trop près du public dans l'aigu.
fn too_close(scene: &SoundScene, audience: &[DVec3]) -> Vec<String> {
    let speed = scene.atmosphere.speed_of_sound();
    let mut out = Vec::new();
    for model in &scene.playing {
        let directivity = model.balloons.main();
        let mine = scene.sources().filter(|s| std::ptr::eq(s.balloons, model.balloons));
        let nearest = mine.flat_map(|s| audience.iter().map(|p| (*p - s.origin).length())).fold(f64::INFINITY, f64::min);
        // Dimensions inconnues : les notes du ballon le disent déjà.
        let Some(limit) = directivity.far_field_hz(nearest, speed) else { continue };
        if limit < directivity.band_hz()[1] {
            out.push(format!("{} : l'écoute la plus proche est à {nearest:.1} m. Au-dessus de {limit:.0} Hz, c'est trop près pour un ballon : le niveau y est approximatif.", model.name));
        }
    }
    out
}

/// Ce que le calcul renvoie, et ce qu'il laisse de côté.
fn reflections(scene: &SoundScene) -> Vec<String> {
    let r = &scene.reflections;
    if r.is_empty() {
        return vec!["Champ direct seul : ni réflexion, ni masquage par un obstacle ou un balcon.".into()];
    }
    let ground = r.ground().map(|m| format!("le sol ({}), plat à l'altitude 0", m.name));
    let faces = (r.faces() > 0).then(|| match r.faces() {
        1 => "une face d'objet 3D".to_string(),
        n => format!("{n} faces d'objets 3D"),
    });
    let listed = ground.into_iter().chain(faces).collect::<Vec<_>>().join(" et ");
    let mut out = vec![
        format!("Premières réflexions : {listed}. Un rebond, ou deux si l'un est au sol. Les surfaces ne renvoient rien, et la réverbération n'est pas calculée."),
        "Sous 160 Hz, une réflexion s'ajoute avec sa phase ; au-dessus de 320 Hz, en énergie : ses creux et ses bosses ne se voient pas sur la carte, mais s'entendent à l'écoute.".into(),
        "L'autofilter et les gains proposés ne regardent que le son direct.".into(),
    ];
    if r.faces() > 0 {
        out.push("Un objet 3D arrête les réflexions qui le croisent, mais pas le son direct, sauf par le calcul d'ondes. Ses faces de moins de 1 m² ne comptent pas.".into());
    }
    if r.dropped > 0 {
        out.push(format!("{} petites faces d'objets 3D laissées de côté : le calcul garde les {} plus grandes.", r.dropped, super::reflection::MAX_FACES));
    }
    out
}

fn assumptions(scene: &SoundScene, audience: &[DVec3]) -> Vec<String> {
    let mut out: Vec<String> = scene.problems.iter().map(|p| format!("Données ignorées, {p}")).collect();
    for model in &scene.playing {
        let b = model.balloons.main();
        let [low, high] = b.band_hz();
        if b.is_generated() {
            out.push(format!("{} : ballon fabriqué, de {low:.0} à {high:.0} Hz.", model.name));
        } else {
            let example = if b.is_synthetic() { " Données d'exemple, aucun matériel réel." } else { "" };
            let rest = if b.is_whole() { "Hors de cette bande" } else { "Hors de cette bande et des directions mesurées" };
            out.push(format!("{} : ballons complexes de {low:.0} à {high:.0} Hz, supposés réglés à plat dans l'axe. {rest}, le ballon fabriqué d'après la fiche et les relevés les remplace.{example}", model.name));
        }
        // Deux enceintes peuvent partager un fichier : ses notes ne se répètent pas.
        for note in b.notes() {
            if !out.contains(note) {
                out.push(note.clone());
            }
        }
    }
    out.extend(too_close(scene, audience));
    let guides = scene.sources().filter(|s| s.is_guide());
    let mut lows: Vec<f64> = guides.filter_map(|s| s.band_hz.map(|[low, _]| low)).collect();
    lows.sort_by(f64::total_cmp);
    lows.dedup();
    if !lows.is_empty() {
        let list = lows.iter().map(f64::to_string).collect::<Vec<_>>().join(", ");
        out.push(format!("Grave des enceintes à guide coupé à la limite de leur fiche ({list} Hz, −6 dB), à 24 dB par octave : pente et phase supposées (Linkwitz-Riley)."));
    }
    out.extend(reflections(scene));
    if let Some(w) = scene.usable_waves() {
        out.extend(super::waves::assumptions(w));
    }
    out.extend([
        "Niveaux relatifs : la sensibilité et le SPL max de l'enceinte ne sont pas mesurés.",
    ]
    .map(String::from));
    let ideal = match scene.phase {
        Phase::Real => None,
        Phase::Sides => Some("Phase idéale sauf L/R : les sources du même canal arrivent partout ensemble et en phase, et celles qui jouent en mono se calent sur elles. La gauche et la droite gardent leur vrai écart. Retards et polarités réglés sont ignorés. Sur place, un réglage n'aligne qu'un endroit à la fois."),
        Phase::Ideal => Some("Phase idéale partout : grappes, subs et enceintes arrivent partout ensemble et en phase, gauche et droite comprises : l'écoute n'a plus d'image stéréo hors du centre. Retards et polarités réglés sont ignorés. Sur place, un réglage n'aligne qu'un endroit à la fois."),
    };
    if let Some(ideal) = ideal {
        out.push(ideal.into());
    } else {
        out.extend([
            "Sous 160 Hz, grappes, subs et enceintes s'additionnent avec leur phase, en supposant le même signal partout ; au-dessus de 320 Hz, en énergie, sans interférence entre eux.",
            "Phases calculées sur les filtres et les distances : celle du processeur n'est pas mesurée, ni celle des haut-parleurs dont le ballon est fabriqué. Un retard trouvé ici est un point de départ, à vérifier sur place.",
        ]
        .map(String::from));
    }
    if !scene.cabinets.is_empty() {
        out.push("Enceintes posées : ouverture et bande de leur fiche, sub omnidirectionnel, même niveau à 1 m qu'une boîte de grappe avant leur gain. L'autofilter les règle aussi, sauf les subs.".into());
    }
    if scene.active_cabinets().iter().any(|c| c.sources.len() > 1 && c.sources.iter().any(|s| s.balloons.main().is_generated())) {
        out.push("Montages de subs : caisses omnidirectionnelles, identiques et sans masquage. L'arrière s'annule ici mieux que sur place.".into());
    }
    out
}

/// Plan vertical dans l'axe d'une grappe, assez grand pour contenir la scène.
pub(crate) fn slice_plane(array: &PlacedSystem, scene: &SoundScene) -> Surface {
    const MARGIN_M: f64 = 3.0;
    let (sa, ca) = array.azimuth_deg.to_radians().sin_cos();
    let ahead = DVec3::new(ca, sa, 0.0);
    let base = DVec3::new(array.x, array.y, 0.0);
    let corners = scene.surfaces.iter().filter(|s| s.enabled).flat_map(Surface::corners);
    let (mut reach, mut top) = (30.0f64, 4.0f64);
    for c in corners.chain(array.corners.iter().copied()) {
        reach = reach.max((c - base).dot(ahead));
        top = top.max(c.z);
    }
    let width = reach + MARGIN_M;
    let middle = base + ahead * (width / 2.0);
    Surface {
        id: format!("slice-{}", array.id),
        name: "Coupe".into(),
        role: SurfaceRole::Wall,
        x: middle.x,
        y: middle.y,
        z: 0.0,
        // La largeur d'une surface est perpendiculaire à son azimut.
        azimuth_deg: array.azimuth_deg - 90.0,
        incline_deg: 90.0,
        length: top + MARGIN_M,
        front_width: width,
        rear_width: width,
        ear_height: 0.0,
        enabled: true,
        max_relative_db: None,
        target_levels_dba: None,
    }
}

/// Renseigne la cible des surfaces d'écoute, par rapport à leur moyenne commune.
fn add_targets(
    aim: &Aim,
    band: BandSelection,
    scene: &SoundScene,
    reference_db: Option<f64>,
    results: &mut [SurfaceLevels],
) -> Result<(), String> {
    let wanted = |level: f64| match band {
        BandSelection::ThirdOctave { frequency_hz } => aim.group.band_level_db(level, frequency_hz),
        BandSelection::Wide => level,
    };
    let enabled = scene.surfaces.iter().filter(|s| s.enabled);
    let mut found = Vec::new();
    // Moyenne de la cible sur tout le public.
    let (mut target_sum, mut area) = (0.0, 0.0);
    for (i, s) in enabled.enumerate().filter(|(_, s)| s.role == SurfaceRole::Audience) {
        let r = &results[i];
        let points: Vec<DVec3> = r.points.chunks(3).map(DVec3::from_slice).collect();
        let levels = aim.levels_on(s, &points, r.columns)?;
        let targets: Vec<f64> = levels.iter().map(|&l| wanted(l)).collect();
        let w = weights(r.columns, r.rows, s.front_width, s.rear_width);
        let size = s.length * (s.front_width + s.rear_width) / 2.0;
        target_sum += stats(&targets, &w).mean_db * size;
        area += size;
        let middle = r.columns / 2;
        let edges_dba = [levels[middle], levels[levels.len() - r.columns + middle]];
        found.push((i, targets, edges_dba, w));
    }
    for (i, targets, edges_dba, w) in found {
        let errors_db: Vec<f64> = results[i]
            .levels_db
            .iter()
            .zip(&targets)
            .map(|(level, t)| Corridor::up_to(t - target_sum / area).error(level - reference_db.unwrap_or(0.0)))
            .collect();
        let error_db = (!errors_db.is_empty()).then(|| {
            let total: f64 = errors_db.iter().zip(&w).map(|(e, w)| w * e * e).sum();
            (total / w.iter().sum::<f64>()).sqrt()
        });
        results[i].target = Some(SurfaceTarget { errors_db, edges_dba, error_db });
    }
    Ok(())
}

/// Niveau sur toutes les surfaces actives. `spacing_m` : pas de grille visé.
/// `slice_array` : grappe dans l'axe de laquelle calculer une coupe verticale.
/// `filters` : filtres par boîte à appliquer, sinon grappes brutes.
pub fn predict(
    scene: &SoundScene,
    band: BandSelection,
    spacing_m: f64,
    slice_array: Option<&str>,
    filters: Option<&FilterSet>,
) -> Result<LevelMaps, String> {
    scene.atmosphere.check()?;
    let lines = band.lines()?;
    let field = Field::new(scene, filters);

    let levels_on = |s: &Surface| -> Result<SurfaceLevels, String> {
        s.check()?;
        let grid = s.grid(spacing_m);
        let levels =
            if field.is_silent() || !s.enabled { Vec::new() } else { field.levels_db(&grid.points, &lines) };
        let stats = (!levels.is_empty()).then(|| {
            stats(&levels, &weights(grid.columns, grid.rows, s.front_width, s.rear_width))
        });
        Ok(SurfaceLevels {
            id: s.id.clone(),
            columns: grid.columns,
            rows: grid.rows,
            points: grid.points.iter().flat_map(|p| p.to_array()).collect(),
            levels_db: levels,
            stats,
            target: None,
        })
    };

    let mut surfaces = Vec::new();
    // Moyenne des surfaces d'écoute, pondérée par leur aire réelle.
    let (mut reference, mut reference_area) = (0.0, 0.0);
    for s in scene.surfaces.iter().filter(|s| s.enabled) {
        let result = levels_on(s)?;
        if let (SurfaceRole::Audience, Some(st)) = (s.role, &result.stats) {
            let area = s.length * (s.front_width + s.rear_width) / 2.0;
            reference += st.mean_db * area;
            reference_area += area;
        }
        surfaces.push(result);
    }

    // Une surface exclue n'arrête pas le calcul, même mal cotée.
    let excluded = scene.surfaces.iter().filter(|s| !s.enabled).filter_map(|s| levels_on(s).ok()).collect();

    let reference_db = (reference_area > 0.0).then(|| reference / reference_area);
    // Une cible inutilisable n'empêche pas la carte : l'autofilter et la liste
    // des surfaces portent le message.
    if let Ok(Some(aim)) = Aim::new(scene) {
        let _ = add_targets(&aim, band, scene, reference_db, &mut surfaces);
    }

    let listened = scene.surfaces.iter().filter(|s| s.enabled).zip(&surfaces).filter(|(s, _)| s.role == SurfaceRole::Audience);
    let audience: Vec<DVec3> = listened.flat_map(|(_, r)| r.points.chunks(3).map(DVec3::from_slice)).collect();
    let slice = slice_array
        .and_then(|id| scene.arrays.iter().find(|a| a.id == id))
        .map(|a| levels_on(&slice_plane(a, scene)))
        .transpose()?;

    Ok(LevelMaps {
        surfaces,
        excluded,
        slice,
        reference_db,
        speed_of_sound: scene.atmosphere.speed_of_sound(),
        assumptions: assumptions(scene, &audience),
    })
}

/// Réponse par tiers d'octave en un point. `surface` : la surface d'écoute qui
/// le porte, pour y lire aussi la cible.
pub fn point_response(
    scene: &SoundScene,
    point: DVec3,
    surface: Option<&str>,
    filters: Option<&FilterSet>,
) -> Result<PointResponse, String> {
    scene.atmosphere.check()?;
    let field = Field::new(scene, filters);
    if field.is_silent() {
        return Err("aucune enceinte active".into());
    }
    let has_subs = scene.sources().any(PlacedSource::is_sub);
    let frequencies_hz = match has_subs {
        true => [&SUB_THIRD_OCTAVES_HZ[..], &THIRD_OCTAVES_HZ[..]].concat(),
        false => THIRD_OCTAVES_HZ.to_vec(),
    };
    let levels = frequencies_hz
        .iter()
        .map(|&frequency_hz| {
            let lines = BandSelection::ThirdOctave { frequency_hz }.lines()?;
            Ok(field.levels_db(&[point], &lines)[0])
        })
        .collect::<Result<_, String>>()?;
    let surface = scene
        .surfaces
        .iter()
        .find(|s| Some(s.id.as_str()) == surface && s.role == SurfaceRole::Audience);
    let aim = Aim::new(scene).ok().flatten();
    let aimed = aim.as_ref().zip(surface).and_then(|(aim, s)| {
        let level = aim.level_at(s, point, s.fraction_at(point)).ok()?;
        Some((level, frequencies_hz.iter().map(|&f| aim.group.band_level_db(level, f)).collect()))
    });
    let (target_level_dba, target_db) = aimed.unzip();
    Ok(PointResponse {
        frequencies_hz,
        levels_db: levels,
        target_db,
        target_level_dba,
    })
}
