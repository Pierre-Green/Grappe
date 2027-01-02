//! Le grave de la scène, calculé comme une onde par `grappe_wave` : ce qu'on lui donne, et ce
//! qu'on en retient.
//!
//! Il remplace, aux fréquences de `lines`, le son direct et les réflexions de `field` : les
//! objets y arrêtent le son, qui les contourne, et une salle y résonne.

use super::autofilter::FilterSet;
use super::field::{BandSelection, Field};
use super::material::{Material, MaterialFamily, Nature, AIR_DENSITY};
use super::predict::slice_plane;
use super::scene::{Phase, SoundScene, Surface};
use glam::{DAffine3, DVec3};
pub use grappe_wave::{Engine, Waves, CANCELLED};
use grappe_wave::{solve, Mesh, Problem, Skin, Source};
use num_complex::Complex64;
use std::f64::consts::TAU;

/// Tiers d'octave calculés ainsi, Hz.
const BANDS_HZ: [f64; 8] = [31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0];
/// En dessous de ce nombre de points, la grille peut s'affiner sans se faire attendre.
const FINE_NODES: usize = 1_500_000;
/// Où la masse d'une paroi est lue, Hz : le milieu de ce qui est calculé.
const MASS_AT_HZ: f64 = 80.0;
/// Distance où l'on relève ce que rayonne une enceinte, m.
const FAR_M: f64 = 50.0;

/// Un objet de la scène, avec toute sa forme.
pub struct Solid<'a> {
    pub points: &'a [DVec3],
    pub triangles: &'a [[usize; 3]],
    pub to_room: DAffine3,
    pub material: &'a Material,
    /// Épaisseur des parois d'un objet creux, mm. `None` : plein.
    pub wall_mm: Option<f64>,
}

/// Les fréquences à calculer : celles des cartes et de la réponse en un point.
fn lines() -> Vec<f64> {
    let bands = BANDS_HZ.map(|frequency_hz| BandSelection::ThirdOctave { frequency_hz });
    let mut out: Vec<f64> = bands.iter().chain(&[BandSelection::Wide]).flat_map(|b| b.lines().unwrap_or_default()).collect();
    out.retain(|f| *f < top(BANDS_HZ[7]));
    out.sort_by(f64::total_cmp);
    out.dedup();
    out
}

/// Le haut d'un tiers d'octave.
fn top(center: f64) -> f64 {
    center * 2f64.powf(0.14)
}

/// Une admittance réelle qui absorbe cette part d'un son venu de partout (Paris).
fn admittance_of(absorption: f64) -> f64 {
    let absorbed = |z: f64| 8.0 / z * (1.0 + 1.0 / (1.0 + z) - 2.0 / z * (1.0 + z).ln());
    // Le côté dur de la courbe ; au-delà de 0,95, aucune paroi de ce genre n'absorbe plus.
    let (mut soft, mut hard) = (1.57f64, 1e6);
    if absorption >= absorbed(soft) {
        return 1.0 / soft;
    }
    for _ in 0..60 {
        let middle = (soft * hard).sqrt();
        if absorbed(middle) > absorption { soft = middle } else { hard = middle }
    }
    if hard > 9e5 { 0.0 } else { 1.0 / hard }
}

/// Ce que fait une paroi de ce matériau. L'absorption des tables compte ce qui traverse : pour
/// une paroi mince, on ne la compte pas deux fois.
fn skin(material: &Material, wall_mm: Option<f64>) -> Skin<'_> {
    let matter = material.matter.as_ref();
    if let Some(soil) = matter.filter(|m| material.family == MaterialFamily::Ground && matches!(m.nature, Nature::Porous { .. })) {
        return Skin { admittance: Box::new(|f| soil.impedance(f).inv()), mass_kg_m2: None };
    }
    let wall = matter.zip(wall_mm).map(|(m, t)| (m, t / 1000.0));
    let crossed = |f: f64| wall.map_or(0.0, |(m, t)| m.transmission(t, f).norm());
    let kept = crossed(MASS_AT_HZ).clamp(1e-6, 1.0);
    let mass = 2.0 * AIR_DENSITY * 343.2 / (TAU * MASS_AT_HZ) * (1.0 / (kept * kept) - 1.0).sqrt();
    let lost = (material.absorption[0] - crossed(125.0).powi(2)).max(0.0);
    let admittance = admittance_of(lost);
    Skin { admittance: Box::new(move |_| admittance.into()), mass_kg_m2: wall.map(|_| mass) }
}

/// Il y a de quoi arrêter ou renvoyer le son.
pub fn useful(scene: &SoundScene) -> bool {
    scene.reflections.ground().is_some() || !scene.solids.is_empty()
}

/// Calcule le grave autour des surfaces actives, des `places` et de la coupe. `filters` et
/// `slice_array` : comme `predict`.
pub fn compute(
    scene: &SoundScene,
    places: &[DVec3],
    slice_array: Option<&str>,
    filters: Option<&FilterSet>,
    engine: Engine,
    goes_on: &(dyn Fn() -> bool + Sync),
) -> Result<Waves, String> {
    scene.atmosphere.check()?;
    if scene.phase != Phase::Real {
        return Err("le calcul d'ondes demande la phase réelle".into());
    }
    if !useful(scene) {
        return Err("ni sol, ni objet 3D avec un matériau : rien ne change le son direct".into());
    }
    let field = Field::new(scene, filters);
    let speed = scene.atmosphere.speed_of_sound();
    let (mut skins, mut meshes) = (Vec::new(), Vec::new());
    let ground = scene.reflections.ground().map(|m| {
        skins.push(skin(m, None));
        0
    });
    for s in &scene.solids {
        let at: Vec<DVec3> = s.points.iter().map(|p| s.to_room.transform_point3(*p)).collect();
        meshes.push(Mesh { triangles: s.triangles.iter().map(|t| t.map(|i| at[i])).collect(), skin: skins.len(), solid: s.wall_mm.is_none() });
        skins.push(skin(s.material, s.wall_mm));
    }
    let name = |id: &str| scene.active().find(|s| s.id == id).map_or(String::new(), |s| s.name.into());
    let sources = field
        .playing()
        .map(|p| {
            let at = p.source.origin;
            let field = &field;
            let plays = move |hz: f64| {
                let radiator = field.radiator(p, hz);
                let arrived = Complex64::from_polar(FAR_M, TAU * hz / speed * FAR_M);
                let mut out = [Complex64::default(); 4];
                for (d, weight) in directions() {
                    let v = radiator.pressure(at + d * FAR_M);
                    let v = Complex64::new(v.re, v.im) * arrived * weight;
                    out[0] += v;
                    for (sum, c) in out[1..].iter_mut().zip(d.to_array()) {
                        *sum += v * 3.0 * c;
                    }
                }
                out
            };
            Source { name: name(p.system), at, plays: Box::new(plays) }
        })
        .collect::<Vec<_>>();
    let mut patches: Vec<[DVec3; 4]> = scene.surfaces.iter().filter(|s| s.enabled && s.check().is_ok()).map(Surface::corners).collect();
    let array = slice_array.and_then(|id| scene.arrays.iter().find(|a| a.id == id));
    patches.extend(array.map(|a| slice_plane(a, scene).corners()));
    let problem = Problem {
        speed_m_s: speed,
        air_density: AIR_DENSITY,
        skins,
        ground,
        meshes,
        sources,
        points: places.to_vec(),
        patches,
        lines_hz: lines(),
        tops_hz: BANDS_HZ.iter().rev().take(5).map(|f| top(*f)).collect(),
        fine_nodes: FINE_NODES,
    };
    solve(&problem, engine, goes_on)
}

/// Quatorze directions et leurs poids : la part égale partout et celle qui suit un axe s'en
/// tirent exactement (Lebedev).
fn directions() -> impl Iterator<Item = (DVec3, f64)> {
    let axes = [DVec3::X, DVec3::Y, DVec3::Z].into_iter().flat_map(|d| [(d, 1.0 / 15.0), (-d, 1.0 / 15.0)]);
    let corners = (0..8).map(|i| (DVec3::from_array(std::array::from_fn(|a| if i >> a & 1 == 0 { 1.0 } else { -1.0 })).normalize(), 3.0 / 40.0));
    axes.chain(corners)
}

/// Ce que dit la prédiction quand elle s'en sert.
pub(crate) fn assumptions(w: &Waves) -> Vec<String> {
    let high = w.lines_hz().iter().copied().fold(0.0, f64::max);
    let mut out = vec![
        format!("Jusqu'à {high:.0} Hz, calcul d'ondes ({}, maille de {:.0} cm) : le son contourne les objets, résonne entre les parois et traverse celles qui sont légères. Au-dessus, premières réflexions seules, et un objet n'arrête pas le son direct.", w.engine, w.step_m * 100.0),
        "Calcul d'ondes : sous 125 Hz, l'absorption des matériaux est supposée la même qu'à 125 Hz, sauf celle d'un sol poreux. Un objet plein ne laisse rien passer, un objet creux laisse passer selon sa masse.".into(),
        "Calcul d'ondes : chaque enceinte est réduite à une source ronde et à une source dirigée. Sa caisse n'arrête pas le son.".into(),
    ];
    if w.cut_short {
        out.push(format!("Calcul d'ondes arrêté après {:.0} s de son, alors que la salle résonnait encore : les résonances sont un peu sous-estimées.", w.simulated_s));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_absorption_gives_back_its_admittance() {
        // Ce qu'absorbe cette admittance, angle par angle, pour un son venu de partout.
        let absorbed = |y: f64| {
            let step = std::f64::consts::FRAC_PI_2 / 20_000.0;
            (0..20_000).map(|i| (i as f64 + 0.5) * step).map(|a| (1.0 - ((a.cos() - y) / (a.cos() + y)).powi(2)) * (2.0 * a).sin() * step).sum::<f64>()
        };
        for known in [0.01, 0.02, 0.1, 0.3, 0.6, 0.9] {
            let found = absorbed(admittance_of(known));
            assert!((found - known).abs() < 1e-3, "{known} : {found}");
        }
        assert_eq!(admittance_of(0.0), 0.0);
        assert!(admittance_of(1.0) < 0.64);
    }
}
