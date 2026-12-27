//! Le modèle d'une fiche, dont on tire son ballon, et l'air contre des références externes : ISO 9613-1, le
//! relevé VACS du guide isophase, et des cas à solution connue.

use glam::DVec3;
use grappe_acoustics::air::Atmosphere;
use grappe_acoustics::model::Model;
use grappe_acoustics::sheet::SpeakerAcousticsModel;
use grappe_acoustics::source::{band_response, crossover, horizontal_attenuation_db, Complex, Mouth, Pattern};

fn sheet(cca: bool) -> SpeakerAcousticsModel {
    let raw = if cca {
        include_str!("../../../src-tauri/assets/speakers/sa303-cca.json")
    } else {
        include_str!("../../../src-tauri/assets/speakers/sa303-isophase.json")
    };
    let sheet: serde_json::Value = serde_json::from_str(raw).unwrap();
    serde_json::from_value(sheet["acoustics"].clone()).unwrap()
}

/// Une fiche, et sa bande utile.
type Sheet = (Pattern, Option<[f64; 2]>);

fn single(mouth: Mouth) -> Sheet {
    (Pattern::Guide(mouth), None)
}

fn level((pattern, band_hz): Sheet, f: f64, p: DVec3) -> f64 {
    10.0 * Model::new(pattern, band_hz, f, 343.2).pressure(p).norm_sqr().log10()
}

#[test]
fn absorption_matches_the_iso_9613_tables() {
    // ISO 9613-2, tableau 2 (dB/km), lui-même tiré d'ISO 9613-1.
    for (t, h, expected) in [
        (10.0, 70.0, [0.4, 1.0, 1.9, 3.7, 9.7, 32.8, 117.0]),
        (20.0, 70.0, [0.3, 1.1, 2.8, 5.0, 9.0, 22.9, 76.6]),
        (15.0, 20.0, [0.6, 1.2, 2.7, 8.2, 28.2, 88.8, 202.0]),
        (15.0, 80.0, [0.3, 1.1, 2.4, 4.1, 8.3, 23.7, 82.8]),
    ] {
        let air = Atmosphere { temperature_c: t, humidity_pct: h, pressure_kpa: 101.325 };
        for (i, e) in expected.iter().enumerate() {
            // Fréquences médianes exactes des octaves, comme la norme.
            let f = 1000.0 * 10f64.powf(0.3 * (i as f64 - 3.0));
            let got = air.absorption_db_per_m(f) * 1000.0;
            assert!((got - e).abs() < 0.06 + 0.02 * e, "{t} °C {h} % {f:.0} Hz : {got:.2} pour {e}");
        }
    }
}

#[test]
fn a_single_isophase_box_matches_the_simulated_polars() {
    // `Acoustics/Simulations/wg_isophase_vacs_ampphase.txt`, dB re l'axe. Seul
    // le lobe principal est recoupé : c'est lui que `D` et `R` identifient.
    // La simulation est celle du guide seul.
    let source = single(Mouth { omni_below_hz: None, ..Mouth::from_model(&sheet(false)).unwrap() });
    let at = |deg: f64| {
        let a = deg.to_radians();
        // 200 m : champ lointain, comme des polaires.
        DVec3::new(a.cos(), 0.0, a.sin()) * 200.0
    };
    for (f, deg, expected) in [
        (493.0, 30.0, -2.1), (493.0, 60.0, -7.2),
        (1003.0, 10.0, -1.0), (1003.0, 20.0, -4.0), (1003.0, 30.0, -9.6),
        (1973.0, 5.0, -0.9), (1973.0, 10.0, -3.8), (1973.0, 15.0, -9.6),
        (4010.0, 5.0, -4.0),
    ] {
        let got = level(source, f, at(deg)) - level(source, f, at(0.0));
        // Le modèle n'a pas de baffle : il sous-estime un peu l'atténuation
        // très hors axe dans le grave.
        let tolerance = if deg > 45.0 { 2.0 } else { 1.2 };
        assert!((got - expected).abs() < tolerance, "{f} Hz à {deg}° : {got:.2} pour {expected}");
    }
}

/// Relevé CCA au bord du secteur (`edgeLevelDb` de la fiche, 6,5°, re l'axe). L'accord
/// est moins bon que pour l'isophase : `D` et `R` y sont corrélés, et le guide
/// réel n'est pas un arc parfait. Ce test chiffre l'écart et l'empêche de croître.
#[test]
fn a_cca_box_matches_its_measured_sector_edge_within_a_few_db() {
    let acoustics = &sheet(true);
    let source = single(Mouth::from_model(acoustics).unwrap());
    let a = 6.5f64.to_radians();
    let edge = DVec3::new(a.cos(), 0.0, a.sin()) * 200.0;
    let measured = &acoustics.guide_measurement.as_ref().unwrap().edge_level_db;
    let gaps: Vec<f64> = measured
        .iter()
        .map(|&(f, db)| (level(source, f, edge) - level(source, f, DVec3::X * 200.0) - db).abs())
        .collect();
    let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
    assert!(mean < 2.0, "écart moyen {mean:.1} dB");
    assert!(gaps.iter().all(|g| *g < 4.0), "{gaps:?}");
}

#[test]
fn a_distant_box_follows_the_inverse_square_law() {
    let s = single(Mouth { height_m: 0.4, radius_m: None, half_coverage_deg: 45.0, omni_below_hz: None });
    let drop = level(s, 500.0, DVec3::X * 20.0) - level(s, 500.0, DVec3::X * 40.0);
    assert!((drop - 6.02).abs() < 0.02, "{drop}");
}

#[test]
fn horizontal_law_hits_minus_3_db_at_nominal_coverage_and_never_jumps() {
    assert!((horizontal_attenuation_db(45.0, 2000.0, 45.0) - 3.0).abs() < 1e-9);
    // Continu en passant au-dessus de l'enceinte, où l'azimut bascule.
    let s = single(Mouth { height_m: 0.1, radius_m: None, half_coverage_deg: 45.0, omni_below_hz: None });
    let gap = level(s, 1000.0, DVec3::new(0.01, 0.0, 10.0))
        - level(s, 1000.0, DVec3::new(-0.01, 0.0, 10.0));
    assert!(gap.abs() < 0.1, "{gap}");
}

/// L'ouverture de la fiche se lit par rapport à l'axe : la courbure verticale, qui coûte 5 dB à
/// l'axe du CCA à 16 kHz, ne doit pas être rendue aux côtés.
#[test]
fn a_curved_front_keeps_the_horizontal_coverage_of_the_sheet() {
    let s = single(Mouth { omni_below_hz: None, ..Mouth::from_model(&sheet(true)).unwrap() });
    for f in [2000.0, 8000.0, 16000.0, 20000.0] {
        for deg in [20.0f64, 45.0, 64.0, 87.0, 120.0, 180.0] {
            let a = deg.to_radians();
            let off = level(s, f, DVec3::new(a.cos(), a.sin(), 0.0) * 100.0) - level(s, f, DVec3::X * 100.0);
            let law = -horizontal_attenuation_db(deg, f, 45.0);
            assert!((off - law).abs() < 0.01, "{f} Hz à {deg}° : {off:.2} pour {law:.2}");
        }
    }
}

#[test]
fn the_woofers_are_omnidirectional_below_the_crossover() {
    let s = single(Mouth::from_model(&sheet(false)).unwrap());
    let off = |f: f64, d: DVec3| level(s, f, d * 50.0) - level(s, f, DVec3::X * 50.0);
    for d in [DVec3::Y, -DVec3::X, DVec3::Z] {
        assert!(off(100.0, d).abs() < 0.2, "{d} : {:.2}", off(100.0, d));
    }
    // Le guide reprend la main au-dessus, sans marche au raccord.
    assert!(off(2000.0, -DVec3::X) < -20.0);
    let steps: Vec<f64> = (0..=40).map(|i| off(200.0 * 2f64.powf(f64::from(i) / 20.0), DVec3::Y)).collect();
    assert!(steps.windows(2).all(|w| (w[1] - w[0]).abs() < 0.6), "{steps:?}");
}

/// La fiche dit où s'arrête le grave : −6 dB à `Fs`, puis 24 dB par octave.
#[test]
fn a_guided_box_stops_at_its_low_limit() {
    for cca in [false, true] {
        let mut sheet = sheet(cca);
        let cut = |sheet: &SpeakerAcousticsModel, f: f64| {
            let (pattern, band_hz) = Pattern::from_speaker(sheet).unwrap();
            level((pattern, band_hz), f, DVec3::X * 20.0) - level((pattern, None), f, DVec3::X * 20.0)
        };
        assert_eq!(sheet.fs, 60.0);
        assert!((cut(&sheet, 60.0) + 6.02).abs() < 0.01);
        let slope = cut(&sheet, 7.5) - cut(&sheet, 15.0);
        assert!((slope + 24.0).abs() < 0.2, "{slope} dB par octave");
        assert!(cut(&sheet, 125.0) > -0.5 && cut(&sheet, 250.0) > -0.05 && cut(&sheet, 1000.0) > -1e-3);
        // Une fiche qui ne le dit pas ne coupe rien.
        sheet.fs = 0.0;
        assert_eq!(cut(&sheet, 30.0), 0.0);
    }
}

fn degrees(c: Complex) -> f64 {
    c.im.atan2(c.re).to_degrees()
}

/// Valeurs d'un Linkwitz-Riley du 4e ordre : ±180° au raccord, 90° par ordre au loin.
#[test]
fn a_crossover_turns_the_phase_as_the_real_filter_does() {
    let [low, high] = crossover(100.0, 100.0);
    for way in [low, high] {
        assert!((10.0 * way.norm_sqr().log10() + 6.02).abs() < 0.01);
        assert!((degrees(way).abs() - 180.0).abs() < 1e-6);
    }
    for f in [20.0, 63.0, 100.0, 170.0, 900.0] {
        let [low, high] = crossover(100.0, f);
        let mut sum = low;
        sum.add(high);
        assert!((sum.norm_sqr() - 1.0).abs() < 1e-12, "{f} Hz : la somme garde le niveau");
        assert!((degrees(low) - degrees(high)).abs() < 1e-6, "{f} Hz : les deux voies sont en phase");
        // Retard de phase d'un Butterworth du 2e ordre, deux fois.
        let x = f / 100.0;
        let expected = -2.0 * (std::f64::consts::SQRT_2 * x).atan2(1.0 - x * x).to_degrees();
        let gap = (degrees(low) - expected).rem_euclid(360.0);
        assert!(gap.min(360.0 - gap) < 1e-6, "{f} Hz");
    }
    // Un passe-bas retarde, un passe-haut avance.
    assert!(degrees(crossover(100.0, 10.0)[0]) < 0.0);
    assert!(degrees(band_response([10.0, f64::INFINITY], 100.0)) > 0.0);
}
