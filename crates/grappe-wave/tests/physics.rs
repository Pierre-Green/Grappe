//! Le moteur contre des solutions connues. Chaque cas tourne sur processeur ; `gpu.rs` compare
//! ensuite la carte graphique au processeur.

mod common;

use common::*;
use glam::DVec3;
use grappe_wave::{worst_eigenvalue, Mesh};
use num_complex::Complex64;
use std::f64::consts::TAU;

/// Quels que soient les liens coupés, un cube reste sous la limite : le calcul ne diverge jamais.
#[test]
fn no_wall_can_make_it_unstable() {
    let worst = (0..4096u16).map(worst_eigenvalue).fold(0.0, f64::max);
    assert!(worst < 5.334, "{worst}");
}

/// En champ libre : −6 dB par doublement, et la phase du trajet, dans toutes les directions.
#[test]
fn open_air_matches_a_point_source() {
    let at = DVec3::new(0.3, 0.1, 0.2);
    let points: Vec<DVec3> = [
        DVec3::X * 30.0, DVec3::Y * -30.0, DVec3::new(20.0, 20.0, 0.0), DVec3::new(17.0, 17.0, 17.0), DVec3::new(5.0, 1.0, 2.0), DVec3::new(12.0, -4.0, 7.3),
    ]
    .to_vec();
    let w = run(&free(vec![round("s", at)], points.clone()));
    for p in points {
        let r = (p - at).length();
        for (f, v) in LINES.iter().zip(w.at(p).unwrap()) {
            let known = Complex64::from_polar(1.0 / r, -TAU * f * r / C);
            let ratio = v / known;
            assert!(db(ratio.norm()).abs() < 0.35 && ratio.arg().abs() < 0.06, "{f} Hz à {r:.1} m : {:.2} dB, {:.1}°", db(ratio.norm()), ratio.arg().to_degrees());
        }
    }
}

/// Une source qui suit un axe : rien de côté, l'inverse derrière.
#[test]
fn a_directive_source_keeps_its_shape() {
    let mut p = free(vec![round("s", DVec3::ZERO)], vec![DVec3::X * 15.0, DVec3::X * -15.0, DVec3::Y * 15.0]);
    // Cardioïde vers x.
    p.sources[0].plays = Box::new(|_| [0.5.into(), 0.5.into(), 0.0.into(), 0.0.into()]);
    let w = run(&p);
    let [front, back, side] = [0, 1, 2].map(|i| w.at(p.points[i]).unwrap());
    for i in 2..LINES.len() {
        assert!((db(front[i].norm() * 15.0)).abs() < 0.3, "{}", db(front[i].norm() * 15.0));
        assert!(db(side[i].norm() / front[i].norm()) + 6.0 < 0.4);
        assert!(db(back[i].norm() / front[i].norm()) < -18.0, "{} Hz : {}", LINES[i], db(back[i].norm() / front[i].norm()));
    }
}

/// Un sol dur : la source et son image, même au ras du sol.
#[test]
fn a_hard_ground_is_a_mirror() {
    for height in [0.5, 4.0] {
        let at = DVec3::new(0.0, 0.0, height);
        let points = vec![DVec3::new(25.0, 3.0, 1.7), DVec3::new(8.0, -6.0, 1.7), DVec3::new(30.0, 0.0, 0.0)];
        let mut p = free(vec![round("s", at)], points.clone());
        p.skins = vec![hard()];
        p.ground = Some(0);
        let w = run(&p);
        for point in points {
            for (f, v) in LINES.iter().zip(w.at(point).unwrap()) {
                let known = wave(at, point, *f) + wave(at * DVec3::new(1.0, 1.0, -1.0), point, *f);
                let off = (v - known).norm() * (point - at).length();
                assert!(off < 0.08, "{f} Hz, source à {height} m, {point} : {off}");
            }
        }
    }
}

/// Une salle rectangulaire : ses résonances sont là où la théorie les met.
#[test]
fn a_room_rings_at_its_own_frequencies() {
    let (low, high) = (DVec3::new(-3.0, -2.0, 0.0), DVec3::new(4.0, 3.0, 3.5));
    let size = high - low;
    // Dans deux coins opposés : tous les modes y sont.
    let (at, ear) = (low + DVec3::splat(0.2), high - DVec3::splat(0.2));
    let mut p = free(vec![round("s", at)], vec![ear]);
    p.skins = vec![even(0.01)];
    p.meshes = vec![Mesh { triangles: block(low, high), skin: 0, solid: false }];
    p.fine_nodes = 400_000;
    p.lines_hz = (0..240).map(|i| 20.0 + 0.25 * i as f64).collect();
    let w = run(&p);
    let levels: Vec<f64> = w.at(ear).unwrap().iter().map(|v| v.norm()).collect();
    for (nx, ny, nz) in [(1, 0, 0), (0, 1, 0), (1, 1, 0), (2, 0, 0)] {
        let known = C / 2.0 * (DVec3::new(nx as f64, ny as f64, nz as f64) / size).length();
        let near = (0..levels.len()).filter(|i| (p.lines_hz[*i] / known - 1.0).abs() < 0.05).max_by(|a, b| levels[*a].total_cmp(&levels[*b])).unwrap();
        // Chaque mur est placé à une demi-maille près.
        assert!((p.lines_hz[near] / known - 1.0).abs() < w.step_m / 5.0, "{known:.1} Hz attendu, {:.1} trouvé", p.lines_hz[near]);
    }
}

/// Un mur absorbant, de face : il rend `(1 − β) / (1 + β)`.
#[test]
fn a_wall_returns_what_its_admittance_leaves() {
    let (at, ear) = (DVec3::new(0.0, 0.0, 0.0), DVec3::new(6.0, 0.0, 0.0));
    let wall = 12.0;
    let found = |admittance: Option<f64>| {
        let mut p = free(vec![round("s", at)], vec![ear]);
        if let Some(a) = admittance {
            p.skins = vec![even(a)];
            p.meshes = vec![Mesh { triangles: block(DVec3::new(wall, -20.0, -20.0), DVec3::new(wall + 1.0, 20.0, 20.0)), skin: 0, solid: true }];
        }
        run(&p).at(ear).unwrap()
    };
    let (dry, hard, soft) = (found(None), found(Some(0.0)), found(Some(0.25)));
    for i in 3..LINES.len() {
        let kept = (soft[i] - dry[i]).norm() / (hard[i] - dry[i]).norm();
        assert!((kept - 0.6).abs() < 0.05, "{} Hz : {kept}", LINES[i]);
    }
}

/// Une bâche : la loi de masse, en face.
#[test]
fn a_light_sheet_lets_the_low_end_through() {
    // Près de la bâche : ce qui contourne ses bords pèse alors peu.
    let (at, ear) = (DVec3::ZERO, DVec3::new(8.0, 0.0, 0.0));
    let found = |mass: Option<f64>| {
        let mut p = free(vec![round("s", at)], vec![ear]);
        if let Some(m) = mass {
            p.skins = vec![grappe_wave::Skin { mass_kg_m2: Some(m), ..hard() }];
            let [a, b, c, d] = [(-22.0, -22.0), (22.0, -22.0), (22.0, 22.0), (-22.0, 22.0)].map(|(y, z)| DVec3::new(4.0, y, z));
            p.meshes = vec![Mesh { triangles: vec![[a, b, c], [a, c, d]], skin: 0, solid: false }];
        }
        run(&p).at(ear).unwrap()
    };
    let dry = found(None);
    for mass in [0.65, 5.0] {
        for ((f, v), d) in LINES.iter().zip(found(Some(mass))).zip(&dry).skip(3) {
            // Onde sphérique à travers une bâche sans fin : chaque onde plane perd selon son
            // angle. L'intégrale suit le chemin où elle ne tourne pas.
            let (k, step) = (TAU * f / C, 0.002);
            let through = |i: usize| {
                let s = (i as f64 + 0.5) * step;
                let across = Complex64::new(k, -s);
                (-s * 8.0).exp() * step / (1.0 + Complex64::i() * across * mass / (2.0 * RHO))
            };
            let known = 8.0 * (0..2000).map(through).sum::<Complex64>().norm();
            let off = db(v.norm() / d.norm() / known);
            // La plus lourde laisse si peu passer que le contour des bords s'y ajoute.
            assert!(off.abs() < if mass < 1.0 { 0.4 } else { 2.5 }, "{mass} kg/m², {f} Hz : {off:.2} dB d'écart");
        }
    }
}

/// Derrière un grand mur, le son baisse d'autant plus qu'il est aigu : l'abaque de Maekawa.
#[test]
fn a_wall_casts_a_shadow() {
    let (at, ear) = (DVec3::new(0.0, 0.0, 0.0), DVec3::new(20.0, 0.0, 0.0));
    let mut p = free(vec![round("s", at)], vec![ear]);
    let dry = run(&p).at(ear).unwrap();
    p.skins = vec![hard()];
    // Le bord haut est à 4 m au-dessus de l'axe, les autres sont loin.
    p.meshes = vec![Mesh { triangles: block(DVec3::new(10.0, -40.0, -30.0), DVec3::new(10.1, 40.0, 4.0)), skin: 0, solid: true }];
    let behind = run(&p).at(ear).unwrap();
    for ((f, v), d) in LINES.iter().zip(&behind).zip(&dry).skip(2) {
        let n = 2.0 * f / C * (2.0 * 10f64.hypot(4.0) - 20.0);
        let known = 10.0 * (3.0 + 20.0 * n).log10();
        let off = -db(v.norm() / d.norm()) - known;
        // L'abaque lui-même n'est juste qu'à quelques dB.
        assert!(off.abs() < 3.5, "{f} Hz : {off:.1} dB d'écart à {known:.1}");
    }
}

#[test]
fn a_speaker_inside_a_solid_is_refused() {
    let mut p = free(vec![round("Sub", DVec3::new(5.0, 0.0, 2.0))], vec![DVec3::ZERO]);
    p.skins = vec![hard()];
    p.meshes = vec![Mesh { triangles: block(DVec3::new(0.0, -5.0, -2.0), DVec3::new(10.0, 5.0, 8.0)), skin: 0, solid: true }];
    assert!(try_run(&p).err().unwrap().contains("« Sub »"));
}
