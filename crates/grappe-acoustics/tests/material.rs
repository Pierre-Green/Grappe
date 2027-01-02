//! Ce qui traverse une paroi, comparé à ce qu'on sait calculer à la main.

use grappe_acoustics::material::{Matter, Nature};

fn solid(density_kg_m3: f64, sound_speed_m_s: f64) -> Matter {
    Matter { density_kg_m3, thickness_mm: 100.0, nature: Nature::Solid { sound_speed_m_s, loss_factor: 0.01 } }
}
fn wool(flow_resistivity: f64) -> Matter {
    Matter { density_kg_m3: 40.0, thickness_mm: 50.0, nature: Nature::Porous { flow_resistivity } }
}
fn lost_db(m: &Matter, thickness_m: f64, f: f64) -> f64 {
    -20.0 * m.transmission(thickness_m, f).norm().log10()
}
/// Mur mince : seule sa masse compte.
fn mass_law_db(kg_m2: f64, f: f64) -> f64 {
    let x = std::f64::consts::PI * f * kg_m2 / 413.2;
    10.0 * (1.0 + x * x).log10()
}

#[test]
fn a_thin_wall_follows_the_mass_law() {
    for (matter, thickness_m) in [(solid(2300.0, 3500.0), 0.2), (solid(7850.0, 5100.0), 0.001), (solid(1300.0, 1400.0), 0.0005)] {
        for f in [31.5, 50.0, 100.0] {
            let (found, known) = (lost_db(&matter, thickness_m, f), mass_law_db(matter.density_kg_m3 * thickness_m, f));
            assert!((found - known).abs() < 0.1, "{matter:?} à {f} Hz : {found} au lieu de {known}");
        }
    }
}

#[test]
fn a_tarp_lets_the_subs_through_and_concrete_does_not() {
    assert!(lost_db(&solid(1300.0, 1400.0), 0.0005, 50.0) < 0.5);
    assert!(lost_db(&solid(2300.0, 3500.0), 0.2, 50.0) > 40.0);
}

/// Une demi-longueur d'onde dans la plaque : elle devient transparente, aux pertes près.
#[test]
fn a_lossless_slab_is_transparent_at_half_a_wavelength() {
    let water = Matter { density_kg_m3: 1000.0, thickness_mm: 100.0, nature: Nature::Solid { sound_speed_m_s: 1480.0, loss_factor: 0.0 } };
    assert!(lost_db(&water, 0.74, 1000.0).abs() < 1e-6);
    assert!(lost_db(&water, 0.37, 1000.0) > 20.0);
}

#[test]
fn nothing_comes_out_louder_than_it_went_in() {
    for matter in [solid(2300.0, 3500.0), solid(600.0, 3000.0), wool(5_000.0), wool(200_000.0)] {
        for thickness_m in [0.0001, 0.01, 0.2, 3.0, 20.0] {
            for f in (0..90).map(|i| 20.0 * 2f64.powf(i as f64 / 9.0)) {
                let t = matter.transmission(thickness_m, f).norm();
                assert!(t.is_finite() && t <= 1.0 + 1e-9, "{matter:?}, {thickness_m} m, {f} Hz : {t}");
            }
        }
    }
}

/// Trame immobile et couche mince : seule compte la résistance au passage de l'air, `σ·d`.
#[test]
fn a_heavy_porous_layer_resists_the_air() {
    let heavy = Matter { density_kg_m3: 20_000.0, ..wool(15_000.0) };
    let known = 20.0 * (1.0f64 + 15_000.0 * 0.05 / (2.0 * 413.2)).log10();
    let found = lost_db(&heavy, 0.05, 200.0);
    assert!((found - known).abs() < 1.0, "{found} au lieu de {known}");
}

/// La loi de Miki (1990), ajustée sur des fibres, là où elle vaut : f/σ de 0,01 à 1.
#[test]
fn wool_agrees_with_miki_where_it_was_measured() {
    use realfft::num_complex::Complex64;
    let heavy = Matter { density_kg_m3: 20_000.0, ..wool(15_000.0) };
    for f in [250.0, 500.0, 1000.0, 2000.0, 4000.0] {
        let x = f / 15_000.0f64;
        let z = Complex64::new(1.0 + 0.0699 * x.powf(-0.632), -0.107 * x.powf(-0.632));
        let k = std::f64::consts::TAU * f / 343.2 * Complex64::new(1.0 + 0.109 * x.powf(-0.618), -0.160 * x.powf(-0.618));
        let turn = k * 0.1;
        let t: Complex64 = 2.0 / (2.0 * turn.cos() + Complex64::i() * (z + z.inv()) * turn.sin());
        let (found, known) = (lost_db(&heavy, 0.1, f), -20.0 * t.norm().log10());
        assert!((found - known).abs() < 2.0, "{f} Hz : {found} au lieu de {known}");
    }
}

/// Couche mince et légère : l'air la traverse ou la pousse, sa résistance `σ·d` et sa masse sont
/// en parallèle. Dans le grave, le rideau suit l'air et n'arrête rien.
#[test]
fn a_curtain_moves_with_the_low_end() {
    use realfft::num_complex::Complex64;
    let curtain = Matter { density_kg_m3: 300.0, thickness_mm: 2.0, nature: Nature::Porous { flow_resistivity: 300_000.0 } };
    for f in [50.0, 200.0, 1000.0] {
        let (resistance, mass) = (Complex64::from(600.0), Complex64::new(0.0, std::f64::consts::TAU * f * 0.6));
        let known = 20.0 * (1.0 + resistance * mass / (resistance + mass) / (2.0 * 413.2)).norm().log10();
        let found = lost_db(&curtain, 0.002, f);
        assert!((found - known).abs() < 0.3, "{f} Hz : {found} au lieu de {known}");
    }
}

#[test]
fn wool_stops_more_when_thicker_and_higher() {
    let m = wool(15_000.0);
    assert!(lost_db(&m, 0.2, 1000.0) > lost_db(&m, 0.05, 1000.0) + 3.0);
    assert!(lost_db(&m, 0.1, 4000.0) > lost_db(&m, 0.1, 250.0));
}

#[test]
fn a_wall_has_finite_levels_and_refuses_nonsense() {
    let wall = solid(2300.0, 3500.0).wall(200.0).unwrap();
    assert_eq!(wall.mass_kg_m2, 460.0);
    assert!(wool(1e8).wall(20_000.0).unwrap().through_db.iter().all(|v| v.is_finite()));
    assert!(solid(2300.0, 3500.0).wall(0.0).is_err());
    assert!(solid(f64::NAN, 3500.0).wall(200.0).is_err());
}
