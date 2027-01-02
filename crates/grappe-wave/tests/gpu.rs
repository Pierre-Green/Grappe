//! La carte graphique rend le même résultat que le processeur. Sans carte, le test ne dit rien :
//! c'est alors le processeur qui calcule, et `physics.rs` le vérifie.

mod common;

use common::*;
use glam::DVec3;
use grappe_wave::{solve, Engine, Mesh, Skin, CANCELLED};
use num_complex::Complex64;

/// Tout à la fois : sol poreux, mur plein de biais, bâche creuse, source directive.
#[test]
fn both_engines_agree() {
    let points: Vec<DVec3> = (0..40).map(|i| DVec3::new(2.0 + 0.5 * i as f64, (i % 7) as f64 - 3.0, 1.7)).collect();
    let mut p = free(vec![round("a", DVec3::new(0.0, 2.0, 0.5)), round("b", DVec3::new(0.0, -2.0, 5.0))], points.clone());
    p.sources[1].plays = Box::new(|f| [0.5.into(), 0.4.into(), 0.0.into(), Complex64::new(-0.1, f / 1000.0)]);
    p.skins = vec![
        Skin { admittance: Box::new(|f| 0.03 * Complex64::new(0.0, f / 100.0).sqrt()), mass_kg_m2: None },
        even(0.05),
        Skin { mass_kg_m2: Some(0.65), ..even(0.0) },
    ];
    p.ground = Some(0);
    let tilted = block(DVec3::new(12.0, -3.0, 0.0), DVec3::new(13.0, 1.0, 3.0)).into_iter().map(|t| t.map(|q| DVec3::new(q.x + 0.3 * q.y, q.y, q.z)));
    p.meshes = vec![
        Mesh { triangles: tilted.collect(), skin: 1, solid: true },
        Mesh { triangles: block(DVec3::new(-2.0, -5.0, -1.0), DVec3::new(18.0, 5.0, 7.0)), skin: 2, solid: false },
    ];
    let card = match solve(&p, Engine::Gpu, &|| true) {
        Ok(w) => w,
        Err(e) if e.contains("aucune carte") => return eprintln!("{e}"),
        Err(e) => panic!("{e}"),
    };
    let processor = run(&p);
    let (mut worst, mut loudest) = (0.0f64, 0.0f64);
    for q in points.iter().filter(|q| processor.at(**q).is_some()) {
        for (a, b) in card.at(*q).unwrap().iter().zip(processor.at(*q).unwrap()) {
            worst = worst.max((a - b).norm());
            loudest = loudest.max(b.norm());
        }
    }
    assert!(worst < 1e-3 * loudest, "{worst} pour {loudest}");
    assert_eq!(solve(&p, Engine::Auto, &|| false).err().unwrap(), CANCELLED);
}
