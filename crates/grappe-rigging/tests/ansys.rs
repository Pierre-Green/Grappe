//! Export Ansys de la popup Bumper (`grappe_rigging::ansys`), sur le catalogue
//! livré dans `src-tauri/assets` : équilibre, conventions de repère et cas de
//! référence mesuré dans Ansys.

use grappe_rigging::ansys::{ansys_export, norm, AnsysLoadCase};
use grappe_rigging::bumper::{BumperBarModel, BumperModel};
use grappe_rigging::cluster::{
    single_point_tilts, Cluster, Compartment, JointSetting, RiggingRequest, RiggingSupport,
};
use grappe_rigging::compute_cluster;
use grappe_rigging::settings::{AxisMapping, Settings};
use grappe_rigging::speaker::RiggedSpeaker;

const G: f64 = 9.80665;
const K_DYN: f64 = 1.3;

fn settings() -> Settings {
    Settings {
        safety_factor: 4.0,
        dynamic_factor: K_DYN,
        gravity: G,
        share_per_flank: 0.5,
        axis_mapping: AxisMapping { tool_x: "X".into(), tool_y: "-Y".into() },
        pull_back_tolerance_deg: 10.0,
    }
}

fn catalogue() -> (RiggedSpeaker, BumperModel, BumperBarModel) {
    let speaker =
        serde_json::from_str(include_str!("../../../src-tauri/assets/speakers/sa303-cca.json"))
            .unwrap();
    let bumper =
        serde_json::from_str(include_str!("../../../src-tauri/assets/bumpers/sa303-bumper.json"))
            .unwrap();
    let bar = serde_json::from_str(include_str!(
        "../../../src-tauri/assets/bumper-bars/sa303-bumper-bar.json"
    ))
    .unwrap();
    (speaker, bumper, bar)
}

fn flown(splays: &[f64], tilt: Option<f64>, support: RiggingSupport, points: u8) -> Cluster {
    Cluster {
        id: "t".into(),
        name: format!("{} × SA303-CCA", splays.len() + 1),
        speaker_model_ids: vec!["sa303-cca".into(); splays.len() + 1],
        compartment: Compartment::Flown,
        joints: splays.iter().map(|&splay| JointSetting { splay }).collect(),
        imposed_tilt: tilt,
        pull_back_angle: None,
        pull_back_enabled: false,
        manual_pull_back_tension_n: None,
        rigging: RiggingRequest { support, points, bar_mount_index: None },
        bumper_model_id: "sa303-bumper".into(),
        bumper_height: 0.0,
    }
}

/// Grappe de 8 enceintes : celle du cas de référence Ansys.
const EIGHT: [f64; 7] = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 5.0];

fn export_with(cluster: &Cluster, bumper: &BumperModel) -> AnsysLoadCase {
    let (speaker, _, bar) = catalogue();
    ansys_export(&[speaker], cluster, &settings(), bumper, &[bar])
        .unwrap_or_else(|e| panic!("{}", e.reason))
}

fn export(cluster: &Cluster) -> AnsysLoadCase {
    export_with(cluster, &catalogue().1)
}

/// La grappe accrochée seule au trou `number` du groupe demandé : on vise
/// l'assiette que ce trou donne, le solveur le retient donc.
fn on_hole(splays: &[f64], support: RiggingSupport, number: usize) -> Cluster {
    let (speaker, bumper, bar) = catalogue();
    let probe = flown(splays, None, support, 1);
    let tilts = single_point_tilts(&[speaker], &probe, &bumper, &[bar]).unwrap();
    let hole = tilts
        .iter()
        .find(|h| h.hole_number == number && h.bar_mount_index.unwrap_or(0) == 0)
        .expect("trou déclaré");
    let mut c = probe;
    c.imposed_tilt = Some(hole.tilt_deg);
    if support == RiggingSupport::Bar {
        c.rigging.bar_mount_index = Some(0);
    }
    c
}

fn cluster_weight(boxes: usize) -> f64 {
    let (speaker, _, _) = catalogue();
    boxes as f64 * speaker.mechanical.mass_kg * G * K_DYN
}

fn bar_weight() -> f64 {
    catalogue().2.mass.unwrap().mass_kg * G * K_DYN
}

/// La barre ne pèse que quand on accroche par elle.
fn hung_bar_weight(support: RiggingSupport) -> f64 {
    if support == RiggingSupport::Bar { bar_weight() } else { 0.0 }
}

fn bumper_weight() -> f64 {
    catalogue().1.cad.unwrap().mass_kg * G * K_DYN
}

fn assert_balanced(case: &AnsysLoadCase) {
    let f = norm(case.expected_reaction.total);
    let r = &case.residuals;
    assert!(norm(r.sum_f) < 1e-6 * f, "ΣF = {:?}", r.sum_f);
    // Le CG du bumper est à X = 0,0096 mm, pas exactement dans le plan de
    // symétrie : quelques N·mm autour de Y et Z, rien autour de X.
    assert!(r.sum_m[0].abs() < 1e-6 * f * 657.0, "ΣMx = {:?}", r.sum_m);
    assert!(norm(r.sum_m) < 0.02 * bumper_weight(), "ΣM = {:?}", r.sum_m);
    assert!(norm(case.expected_reaction.moment) < case.expected_reaction.moment_tolerance_nmm);
}

/// Cas de référence : trou 4, k_dyn = 1,3, gravité incluse. La part bumper
/// vaut 75,18 × 1,3 × 9,80665 = 958,4 N, et le total grappe + bumper.
///
/// Dans Ansys, la grappe avait été saisie arrondie (FZ = −8 540 N) ; 8 SA303
/// font 8 536 N : c'est ce total exact, plus 958,4 N, qu'on vérifie ici.
#[test]
fn reference_case_hole_4_with_gravity() {
    let case = export(&on_hole(&EIGHT, RiggingSupport::Bumper, 4));
    assert_eq!(case.fixed_hole.number, 4);
    assert_eq!(case.fixed_hole.scoping, "shackle_pin_4");
    assert!((case.fixed_hole.pos_mm[1] - 384.63).abs() < 1e-9, "Y du trou 4 relevé dans Fusion");
    assert!((case.fixed_hole.pos_mm[2] - 27.0).abs() < 1e-9, "Z du trou 4 relevé dans Fusion");
    assert_eq!(case.fixed_hole.pos_mm[0], 0.0);
    assert!((norm(case.expected_reaction.bumper) - 958.4).abs() < 0.1);
    assert!((norm(case.expected_reaction.cluster) - cluster_weight(8)).abs() < 1e-6);
    let expected = cluster_weight(8) + bumper_weight();
    assert!((case.expected_reaction.total_n - expected).abs() < 1.0);
    // La réaction est l'effort du support sur le bumper : vers le haut.
    assert!(case.expected_reaction.total[2] > 0.0);
    assert!(case.theta_convention.starts_with("θ > 0"));
    assert_balanced(&case);
    // Accélération : vers le haut, k_dyn · g en norme.
    assert!(case.acceleration[2] > 0.0);
    assert!((norm(case.acceleration) - K_DYN * G * 1000.0).abs() < 1e-6);
}

/// Sans masse de bumper, on retrouve exactement le cas sans gravité.
#[test]
fn massless_bumper_gives_back_the_cluster_alone() {
    let mut bumper = catalogue().1;
    bumper.cad.as_mut().unwrap().mass_kg = 0.0;
    let case = export_with(&on_hole(&EIGHT, RiggingSupport::Bumper, 4), &bumper);
    assert_eq!(norm(case.expected_reaction.bumper), 0.0);
    assert!((case.expected_reaction.total_n - cluster_weight(8)).abs() < 1e-6);
    assert_balanced(&case);
}

#[test]
fn every_shackle_hole_alone_is_balanced() {
    for n in 1..=6 {
        let case = export(&on_hole(&EIGHT, RiggingSupport::Bumper, n));
        assert_eq!(case.fixed_hole.number, n, "trou {n}");
        assert!(case.forced_hole.is_none());
        assert_balanced(&case);
    }
}

/// Plus le trou est en arrière, plus l'avant de la grappe descend.
#[test]
fn tilt_is_monotonic_along_the_holes() {
    let (speaker, bumper, bar) = catalogue();
    for (support, count) in [(RiggingSupport::Bumper, 6), (RiggingSupport::Bar, 21)] {
        let probe = flown(&EIGHT, None, support, 1);
        let tilts: Vec<f64> = single_point_tilts(std::slice::from_ref(&speaker), &probe, &bumper, std::slice::from_ref(&bar))
            .unwrap()
            .into_iter()
            .filter(|h| h.bar_mount_index.unwrap_or(0) == 0)
            .map(|h| h.tilt_deg)
            .collect();
        assert_eq!(tilts.len(), count);
        let increasing = tilts.windows(2).all(|w| w[1] > w[0]);
        let decreasing = tilts.windows(2).all(|w| w[1] < w[0]);
        assert!(increasing || decreasing, "{support:?} : {tilts:?}");
        // Trous avant et arrière extrêmes : assiettes de signes opposés.
        assert!(tilts[0] * tilts[count - 1] < 0.0, "{support:?} : {tilts:?}");
    }
}

/// Les trous proposés pour une assiette visée la redonnent, recalculés.
#[test]
fn proposed_holes_give_back_the_target_tilt() {
    let target = 1.0;
    let case = export(&flown(&EIGHT, Some(target), RiggingSupport::Bumper, 1));
    assert!(!case.tilt_options.is_empty());
    let errors: Vec<f64> = case.tilt_options.iter().map(|o| o.error_deg.abs()).collect();
    assert!(errors.windows(2).all(|w| w[0] <= w[1]), "triés par écart");
    let best = &case.tilt_options[0];
    let resolved = export(&on_hole(&EIGHT, RiggingSupport::Bumper, best.hole_number));
    assert!((resolved.theta_deg - best.tilt_deg).abs() < 1e-9);
    assert!((resolved.theta_deg - target - best.error_deg).abs() < 1e-9);
}

/// À 2 points, les deux manilles reprennent ensemble grappe + bumper, toutes
/// deux en traction, et l'équilibre tient autour de la manille fixe.
#[test]
fn two_points_carry_the_whole_weight() {
    for support in [RiggingSupport::Bumper, RiggingSupport::Bar] {
        // Assiettes encadrées par les trous extrêmes du groupe : au-delà,
        // aucune paire n'encadre le CG.
        let (speaker, bumper, bar) = catalogue();
        let probe = flown(&EIGHT, None, support, 1);
        let tilts: Vec<f64> = single_point_tilts(&[speaker], &probe, &bumper, &[bar])
            .unwrap()
            .into_iter()
            .map(|h| h.tilt_deg)
            .collect();
        let lo = tilts.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = tilts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        for tilt in [lo + 0.2 * (hi - lo), 0.5 * (lo + hi), lo + 0.8 * (hi - lo)] {
            let case = export(&flown(&EIGHT, Some(tilt), support, 2));
            let second = case.forced_hole.as_ref().expect("2 points");
            assert!(case.fixed_hole.force_n[2] > 0.0 && second.force_n[2] > 0.0);
            let lifted = norm(case.fixed_hole.force_n) + norm(second.force_n);
            let expected = cluster_weight(8) + bumper_weight() + hung_bar_weight(support);
            assert!((lifted - expected).abs() < 1e-6 * expected, "{lifted} ≠ {expected}");
            assert!(norm(case.fixed_hole.force_n) >= norm(second.force_n));
            assert!((case.theta_deg - tilt).abs() < 1e-9);
            assert_balanced(&case);
        }
    }
}

#[test]
fn flanks_are_symmetric_and_rotation_preserves_norms() {
    let case = export(&on_hole(&EIGHT, RiggingSupport::Bumper, 6));
    let [fr, fl, br, bl] = &case.bar_loads;
    // Symétrie : droite et gauche identiques au signe de X près.
    assert_eq!(fr.force_n, fl.force_n);
    assert_eq!(br.force_n, bl.force_n);
    assert_eq!(br.moment_nmm, bl.moment_nmm);
    assert_eq!(fr.ref_point[0], 600.0);
    assert_eq!(fl.ref_point[0], -600.0);
    assert_eq!(bl.ref_point[0], -600.0);
    assert_eq!(fr.scoping, "bar_pivot_r_bore");
    assert_eq!(bl.scoping, "bar_orient_l_bores");
    // Bielle avant : élément à deux forces, aucun moment. Barre arrière :
    // encastrement, moment autour de X seulement, référence au milieu des
    // deux alésages.
    assert_eq!(fr.moment_nmm, [0.0; 3]);
    assert_eq!(fr.bores.len(), 1);
    assert_eq!(br.bores.len(), 2);
    assert!(br.moment_nmm[0].abs() > 1.0 && br.moment_nmm[1] == 0.0 && br.moment_nmm[2] == 0.0);
    for i in 0..3 {
        assert!((br.ref_point[i] - 0.5 * (br.bores[0][i] + br.bores[1][i])).abs() < 1e-9);
    }
    // Le tableau n'a pas de Bearing Load.
    assert!(!case.objects.iter().any(|o| o.ansys_type.contains("Bearing")));

    // Mêmes efforts que le solveur, repère monde, à la rotation près.
    let (speaker, bumper, bar) = catalogue();
    let cluster = on_hole(&EIGHT, RiggingSupport::Bumper, 6);
    let result = compute_cluster(&[speaker], &cluster, &settings(), &bumper, &[bar]).unwrap();
    let bv = &result.bumper_view;
    let rel = |a: f64, b: f64| (a - b).abs() < 1e-9 * b.max(1.0);
    assert!(rel(norm(fr.force_n), bv.pivot_force_global.unwrap().norm()));
    assert!(rel(norm(br.force_n), bv.orientation_force_global.unwrap().norm()));
    assert!(rel(norm(case.fixed_hole.force_n), bv.support_force_n));
    assert!(rel(norm(case.acceleration), K_DYN * G * 1000.0));
}

/// Correctif : la charge manille affichée dans la popup inclut le bumper.
#[test]
fn popup_shackle_load_includes_the_bumper() {
    let (speaker, bumper, bar) = catalogue();
    let cluster = on_hole(&EIGHT, RiggingSupport::Bumper, 4);
    let result = compute_cluster(&[speaker], &cluster, &settings(), &bumper, &[bar]).unwrap();
    let expected = cluster_weight(8) + bumper_weight();
    assert!((result.bumper_view.support_force_n - expected).abs() < 1e-6);
    let point = &result.bumper_view.rigging.as_ref().unwrap().points[0];
    assert!((point.tension_n - expected).abs() < 1e-6);
}

#[test]
fn every_bar_hole_is_balanced_and_carries_everything() {
    for k in 1..=21 {
        let case = export(&on_hole(&EIGHT, RiggingSupport::Bar, k));
        assert_eq!(case.support, RiggingSupport::Bar);
        assert_eq!(case.fixed_hole.number, k, "trou de barre {k}");
        // Le libellé compte depuis le centre de la barre (« trou −4 ») ; la
        // Named Selection suit `holeNumber`, l'ordre déclaré, jamais le libellé.
        assert_eq!(case.fixed_hole.scoping, format!("bar_hole_{k}"));
        let expected = cluster_weight(8) + bumper_weight() + bar_weight();
        assert!((case.expected_reaction.total_n - expected).abs() < 1e-6 * expected);
        assert_balanced(&case);
    }
}

/// Un trou au-delà de sa CMU est signalé.
#[test]
fn overloaded_hole_is_flagged() {
    let mut bumper = catalogue().1;
    bumper.rigging.wll_kg = Some(500.0);
    let case = export_with(&on_hole(&EIGHT, RiggingSupport::Bumper, 4), &bumper);
    assert!(case.fixed_hole.static_load_kg > 500.0);
    assert!(case.warnings.iter().any(|w| w.contains("CMU")));
}

#[test]
fn stack_is_refused() {
    let mut cluster = flown(&EIGHT, None, RiggingSupport::Auto, 1);
    cluster.compartment = Compartment::Stacked;
    let (speaker, bumper, bar) = catalogue();
    assert!(ansys_export(&[speaker], &cluster, &settings(), &bumper, &[bar]).is_err());
}

/// Non-régression : « Grappe droite - 12u -10m - 0d » du projet de dimensionnement,
/// barres avant et arrière droites. Les alésages tombent sur les cotes
/// relevées dans Fusion (±0,01 mm) ; les efforts sont ceux de la géométrie
/// Fusion (liaisons 10 mm plus longues que l'ancien modèle, bumper 3,72 mm
/// au-dessus de l'enceinte).
#[test]
fn regression_grappe_droite_12u() {
    let cluster: Cluster = serde_json::from_str(include_str!(
        "data/grappe-droite-12u.json"
    ))
    .unwrap();
    let case = export(&cluster);
    let close = |a: [f64; 3], b: [f64; 3], tol: f64| (0..3).all(|i| (a[i] - b[i]).abs() < tol);
    // Cotes Fusion (repère CAO) des alésages.
    let fr = &case.bar_loads[0];
    assert!(close(fr.bores[0], [600.0, 12.567, -81.593], 0.01), "{:?}", fr.bores);
    let br = &case.bar_loads[2];
    assert_eq!(br.name, "orientation_bar_r");
    let upper = if br.bores[0][2] > br.bores[1][2] { 0 } else { 1 };
    assert!(close(br.bores[upper], [600.0, 675.14, -234.56], 0.01), "{:?}", br.bores);
    assert!(close(br.bores[1 - upper], [600.0, 676.88, -334.54], 0.01), "{:?}", br.bores);
    // Efforts et moment au milieu des alésages.
    assert!(close(br.force_n, [0.0, -45.826, -3638.962], 0.01), "{:?}", br.force_n);
    assert!((br.moment_nmm[0] - 37_103.23).abs() < 0.1, "{:?}", br.moment_nmm);
    assert!(close(fr.force_n, [0.0, 0.0, -2762.861], 0.1), "{:?}", fr.force_n);
    assert_balanced(&case);
}

/// Barre de déport : sa masse (26,76 kg, relevée dans Fusion) pèse dans
/// l'assiette, dans la charge au trou de levage et dans la réaction attendue,
/// à son CG dans la position du montage.
#[test]
fn bar_mass_is_hung_with_the_bar() {
    let (speaker, bumper, bar) = catalogue();
    assert!((bar.mass.unwrap().mass_kg - 26.760711).abs() < 1e-9);

    let cluster = on_hole(&EIGHT, RiggingSupport::Bar, 11);
    let result = compute_cluster(&[speaker.clone()], &cluster, &settings(), &bumper, &[bar.clone()]).unwrap();
    assert!((result.bar_mass_kg - 26.760711).abs() < 1e-9);
    let expected = cluster_weight(8) + bumper_weight() + bar_weight();
    assert!((result.bumper_view.support_force_n - expected).abs() < 1e-6);

    let case = export(&cluster);
    assert!((norm(case.expected_reaction.bar.unwrap()) - bar_weight()).abs() < 1e-9);
    assert!(!case.warnings.iter().any(|w| w.contains("masse et CG non relevés")));
    assert_balanced(&case);

    // CG relevé dans Fusion sur le montage AR 258 (bar_rear_1) : on le
    // retrouve en CAO.
    let mut rear = flown(&EIGHT, None, RiggingSupport::Bar, 1);
    rear.rigging.bar_mount_index = Some(1);
    let rear = export(&rear);
    assert_eq!(rear.bar_mount_label.as_deref(), Some("AR 258 mm"));
    let cg = rear.bar_cg_mm.unwrap();
    assert!((cg[1] - 599.523).abs() < 1e-9 && (cg[2] - 103.663).abs() < 1e-9, "{cg:?}");
    assert_balanced(&rear);

    // Accroché au bumper, la barre ne compte pas.
    let on_bumper = compute_cluster(
        &[speaker],
        &on_hole(&EIGHT, RiggingSupport::Bumper, 4),
        &settings(),
        &bumper,
        &[bar],
    )
    .unwrap();
    assert_eq!(on_bumper.bar_mass_kg, 0.0);
}

/// Référence CAO Fusion (repère bumper, mm) des 21 trous de levage de la barre
/// sur le montage AR 258 (`bar_rear_1`). Les trois autres montages s'en
/// déduisent : Z identique, Y décalé ou retourné (voir `cad_y`).
const AR258_HOLES_YZ: [[f64; 2]; 21] = [
    [-92.411, 116.482],
    [-22.270, 122.618],
    [47.871, 128.755],
    [118.012, 134.891],
    [188.153, 141.028],
    [258.294, 147.164],
    [328.435, 153.301],
    [398.577, 159.438],
    [468.718, 165.574],
    [538.859, 171.711],
    [609.000, 177.847],
    [679.141, 171.711],
    [749.282, 165.574],
    [819.423, 159.438],
    [889.564, 153.301],
    [959.706, 147.164],
    [1029.847, 141.028],
    [1099.988, 134.891],
    [1170.129, 128.755],
    [1240.270, 122.618],
    [1310.411, 116.482],
];

/// Les 4 montages, désignés par le centre de barre signé du logiciel, avec
/// leur config Fusion et le passage du Y AR 258 au Y du montage.
fn cad_mounts() -> [(f64, &'static str, fn(f64) -> f64); 4] {
    [
        (258.0, "bar_rear_1", |y| y),
        (288.0, "bar_rear_2", |y| y + 30.0),
        (-258.0, "bar_front_1", |y| 702.0 - y),
        (-288.0, "bar_front_2", |y| 672.0 - y),
    ]
}

/// Trous de levage, axes des goupilles de liaison et CG de la barre, pour les
/// 4 montages, contre la CAO Fusion à 0,01 mm.
#[test]
fn bar_geometry_matches_fusion_on_all_four_mounts() {
    use grappe_rigging::bumper::bar_mounts;
    let (_, bumper, bar) = catalogue();
    let cad = bumper.cad.as_ref().unwrap();
    let mounts = bar_mounts(&bumper.rigging, &bar.geometry);
    let tol = 0.01;
    for (centre, config, cad_y) in cad_mounts() {
        let mount = mounts
            .iter()
            .find(|m| m.center_x_mm == centre)
            .unwrap_or_else(|| panic!("{config} : montage {centre} absent"));
        assert_eq!(mount.flipped, centre < 0.0, "{config} : barre retournée à l'avant");
        for (i, &p) in bar.geometry.pickup_holes.iter().enumerate() {
            let got = cad.to_cad(mount.to_bumper(p));
            let [y, z] = AR258_HOLES_YZ[i];
            let want = [0.0, cad_y(y), z];
            assert!(
                (0..3).all(|k| (got[k] - want[k]).abs() < tol),
                "{config} trou {} : {got:?} ≠ {want:?}",
                i + 1
            );
        }
        // Goupilles de liaison : Z = 0, Y = 141 / 531 sur AR 258.
        let mut pins: Vec<[f64; 3]> =
            bar.geometry.link_pins.iter().map(|&p| cad.to_cad(mount.to_bumper(p))).collect();
        pins.sort_by(|a, b| a[1].total_cmp(&b[1]));
        let mut want: Vec<f64> = [141.0, 531.0].iter().map(|&y| cad_y(y)).collect();
        want.sort_by(f64::total_cmp);
        for (p, y) in pins.iter().zip(&want) {
            assert!((p[1] - y).abs() < tol && p[2].abs() < tol, "{config} goupille {p:?}");
        }
        // CG de la barre.
        let m = bar.mass.unwrap();
        let cg = cad.to_cad(mount.to_bumper(m.cg_mm));
        assert!((cg[1] - cad_y(599.523)).abs() < tol, "{config} CG {cg:?}");
        assert!((cg[2] - 103.663).abs() < tol, "{config} CG {cg:?}");
    }
}

/// Le centre de trou exporté (`fixedHole.posMm`) est celui de la CAO, sur les
/// 4 montages, et c'est lui qui sert à l'équilibre (résidus nuls autour de
/// lui). Les libellés « trou ±10 » comptent positif vers l'arrière : trou 21
/// à l'arrière, trou 1 à l'avant, quel que soit le sens de la barre.
#[test]
fn exported_bar_hole_is_the_cad_hole_centre() {
    let (_, bumper, bar) = catalogue();
    let mounts = grappe_rigging::bumper::bar_mounts(&bumper.rigging, &bar.geometry);
    for (centre, config, cad_y) in cad_mounts() {
        let index = mounts.iter().position(|m| m.center_x_mm == centre).unwrap();
        let (speaker, _, _) = catalogue();
        let mut probe = flown(&EIGHT, None, RiggingSupport::Bar, 1);
        probe.rigging.bar_mount_index = Some(index);
        let tilts = single_point_tilts(&[speaker], &probe, &bumper, &[bar.clone()]).unwrap();
        for number in [1, 11, 21] {
            let hole = tilts.iter().find(|h| h.hole_number == number).unwrap();
            let mut c = probe.clone();
            c.imposed_tilt = Some(hole.tilt_deg);
            let case = export(&c);
            assert_eq!(case.fixed_hole.number, number, "{config}");
            let [y, z] = AR258_HOLES_YZ[number - 1];
            let p = case.fixed_hole.pos_mm;
            assert!(
                p[0].abs() < 0.01 && (p[1] - cad_y(y)).abs() < 0.01 && (p[2] - z).abs() < 0.01,
                "{config} trou {number} : {p:?}"
            );
            assert_balanced(&case);
            // Libellé : +10 = arrière (Y+), −10 = avant.
            let rear = p[1] > 351.0;
            let label = &case.fixed_hole.label;
            match number {
                11 => assert!(label.ends_with("trou +0"), "{config} : {label}"),
                _ if rear => assert!(label.ends_with("trou +10"), "{config} trou {number} : {label}"),
                _ => assert!(label.ends_with("trou -10"), "{config} trou {number} : {label}"),
            }
        }
    }
}
