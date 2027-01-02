//! Un projet envoyé s'ouvre ailleurs à l'identique, avec son propre matériel.

use grappe_acoustics::scene::SceneTarget;
use grappe_acoustics::TargetGroup;
use grappe_core::scene::Scene;
use grappe_rigging::bumper::{BumperBarModel, BumperModel};
use grappe_rigging::cluster::Cluster;
use grappe_core::equipment::{fingerprint, EmbeddedMesh, Equipment, Folder, Needs};
use grappe_loudspeaker::set::Reader;
use grappe_loudspeaker::SpeakerData;
use grappe_core::project::{read, read_scene, write};
use grappe_core::speaker::{rigging, SpeakerModel};
use std::collections::BTreeMap;
use std::io::Cursor;

macro_rules! asset {
    ($path:literal) => {
        serde_json::from_str(include_str!(concat!("../../../", $path))).unwrap()
    };
}

const ISOPHASE: &str = "sa303-isophase";
const MESH: &[u8] = b"un modele allege";

fn library() -> Equipment {
    let target = |id: &str, name: &str| -> TargetGroup {
        let points = [20.0, 20_000.0].map(|f| serde_json::json!({"frequencyHz": f, "gainDb": 0.0}));
        serde_json::from_value(serde_json::json!({"id": id, "name": name, "curves": [{"levelDba": 90.0, "points": points}]}))
            .unwrap()
    };
    Equipment {
        speakers: vec![asset!("pieces/sa303/speakers/sa303-isophase.json"), asset!("pieces/sa303/speakers/sa303-cca.json")],
        bumpers: vec![asset!("pieces/sa303/bumpers/sa303-bumper.json")],
        bumper_bars: vec![asset!("pieces/sa303/bumper-bars/sa303-bumper-bar.json")],
        targets: vec![target("t", "Ma cible"), target("other", "Sans rapport")],
        ..Default::default()
    }
}

fn folder(id: &str) -> Result<Option<Folder>, String> {
    if id != ISOPHASE {
        return Ok(None);
    }
    let data: SpeakerData = asset!("pieces/sa303/speaker-data/sa303-isophase/speaker.json");
    let sets = data.measurements.iter().map(|m| (m.id.clone(), fingerprint(m.id.as_bytes()))).collect();
    let mesh = EmbeddedMesh { source: fingerprint(b"original"), light: Some(fingerprint(MESH)) };
    Ok(Some(Folder { data, sets, mesh: Some(mesh), balloons: None }))
}

/// Une pièce modifiée dont les cotes ne ferment plus ne donne pas de charge fausse.
#[test]
fn a_part_that_no_longer_fits_is_refused_by_the_solver() {
    use grappe_rigging::speaker::{check_joint, check_rear_bar, fit_rear_bar};
    use grappe_rigging::{compute_cluster, settings::Settings};
    let lib = library();
    let solve = |speakers: &[SpeakerModel], bumper: &BumperModel, bars: &[BumperBarModel]| {
        let cluster = scene().clusters.remove(0);
        compute_cluster(&rigging(speakers), &cluster, &Settings::default(), bumper, bars).map_err(|e| e.reason)
    };
    let bumper = &lib.bumpers[0];
    assert!(solve(&lib.speakers, bumper, &lib.bumper_bars).is_ok());

    let mut speakers = lib.speakers.clone();
    speakers[0].mechanical.crown.radius += 5.0;
    assert!(speakers[0].check().is_ok(), "une saisie en cours s'enregistre");
    assert!(solve(&speakers, bumper, &lib.bumper_bars).unwrap_err().contains("ne monte pas"));

    // Un clic remet la barre en face des trous.
    fit_rear_bar(&mut speakers[0].mechanical);
    let left = check_rear_bar(&speakers[0].mechanical).unwrap();
    assert!(left.iter().all(|w| w.what.starts_with("e1")), "seul le bout de la barre devient trop court : {left:?}");
    let mut shipped = lib.speakers[0].clone();
    fit_rear_bar(&mut shipped.mechanical);
    let turned = shipped.mechanical.latch.angle_deg - lib.speakers[0].mechanical.latch.angle_deg;
    assert!(turned.abs() < 1e-3, "le verrou tourne de {turned}°");
    let holes = |s: &SpeakerModel| serde_json::to_value(s.mechanical.rear_bar.holes).unwrap();
    for (name, hole) in holes(&lib.speakers[0]).as_object().unwrap() {
        for i in 0..2 {
            let moved = hole[i].as_f64().unwrap() - holes(&shipped)[name][i].as_f64().unwrap();
            assert!(moved.abs() < 0.1, "{name} bouge de {moved} mm sur une barre juste");
        }
    }

    let long = BumperModel { pivot_bar_usable_length_mm: 90.0, ..bumper.clone() };
    assert!(solve(&lib.speakers, &long, &lib.bumper_bars).unwrap_err().contains("ne se goupille pas"));

    // Deux modèles compatibles sur le papier, dont l'ancrage du bas a bougé.
    let mut moved = lib.speakers[0].clone();
    moved.mechanical.anchor.angle_deg += 1.0;
    let error = check_joint(&lib.speakers[0].rigging(), &moved.rigging()).unwrap_err();
    assert!(error.contains("trou d'ancrage"), "{error}");
}

#[test]
fn a_bumper_names_its_own_bar_and_takes_it_along() {
    let mut lib = library();
    let bar = BumperBarModel { id: "a-moi".into(), compatible_bumpers: vec![], ..lib.bumper_bars[0].clone() };
    lib.bumper_bars.push(bar);
    let mine = BumperModel { id: "bumper-a-moi".into(), bumper_bar_id: Some("a-moi".into()), ..lib.bumpers[0].clone() };
    assert_eq!(mine.bar(&lib.bumper_bars).unwrap().id, "a-moi");
    assert_eq!(lib.bumpers[0].bar(&lib.bumper_bars).unwrap().id, "sa303-bumper-bar");
    lib.bumpers.push(mine);

    let mut scene = scene();
    scene.clusters[0].bumper_model_id = "bumper-a-moi".into();
    let needs = Needs::of(&scene);
    scene.equipment.complete(&needs, &lib, folder).unwrap();
    scene.equipment.prune(&needs, &lib);
    let bars: Vec<_> = scene.equipment.bumper_bars.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(bars, ["a-moi"]);
    assert!(scene.equipment.differences(&lib, folder).unwrap().is_empty());
    lib.bumper_bars[1].geometry.wll_kg = 100.0;
    let found = scene.equipment.differences(&lib, folder).unwrap();
    assert_eq!(found[0].parts, ["barre de déport"]);
    scene.equipment.update(&["bumper-a-moi".into()], &lib, folder).unwrap();
    assert_eq!(scene.equipment.bumper_bars[0].geometry.wll_kg, 100.0);
}

fn cluster() -> Cluster {
    serde_json::from_str(include_str!("data/grappe-droite-12u.json")).unwrap()
}

fn scene() -> Scene {
    let mut scene: Scene = serde_json::from_value(serde_json::json!({
        "id": "s", "name": "brouillon", "surfaces": [], "arrays": [],
        "atmosphere": {"temperatureC": 20.0, "humidityPct": 50.0, "pressureKpa": 101.325},
    }))
    .unwrap();
    scene.clusters = vec![Cluster { speaker_model_ids: vec![ISOPHASE.into(); cluster().speaker_model_ids.len()], ..cluster() }];
    scene.target = Some(SceneTarget { group_id: "t".into(), level_dba: 100.0, reference_m: 20.0, drop_per_doubling_db: 3.0 });
    scene
}

/// Une scène et le matériel qu'elle utilise.
fn equipped() -> Scene {
    let mut scene = scene();
    scene.equipment.complete(&Needs::of(&scene), &library(), folder).unwrap();
    scene
}

fn sent(scene: &Scene) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let file = |hash: &str| {
        let known = folder(ISOPHASE)?.unwrap().sets.into_iter().find(|s| s.1 == hash).map(|s| s.0.into_bytes());
        Ok(known.or((hash == fingerprint(MESH)).then(|| MESH.to_vec())))
    };
    write(&mut out, scene, file).unwrap();
    out.into_inner()
}

#[test]
fn a_project_takes_what_it_uses_and_nothing_else() {
    let e = equipped().equipment;
    let ids = |list: Vec<&String>| list.into_iter().cloned().collect::<Vec<_>>();
    assert_eq!(ids(e.speakers.iter().map(|s| &s.id).collect()), [ISOPHASE]);
    assert_eq!((e.bumpers.len(), e.bumper_bars.len(), e.folders.len()), (1, 1, 1));
    assert_eq!(ids(e.targets.iter().map(|s| &s.id).collect()), ["t"]);
}

#[test]
fn a_project_opens_elsewhere_exactly_as_it_was_sent() {
    let scene = equipped();
    let raw = sent(&scene);
    assert_eq!(raw, sent(&scene), "le même projet donne le même fichier");
    let mut files = BTreeMap::new();
    let opened = read(Cursor::new(&raw), "Olympia", |hash, bytes| {
        files.insert(hash.to_string(), bytes.to_vec());
        Ok(())
    })
    .unwrap();
    assert_eq!(opened, Scene { name: "Olympia".into(), ..scene.clone() });
    assert_eq!(files.keys().map(String::as_str).collect::<Vec<_>>(), scene.equipment.files().into_iter().collect::<Vec<_>>());
    assert_eq!(files[&fingerprint(MESH)], MESH);
}

/// Un micro et un décor partent avec le projet, même si aucune enceinte ne cite son fichier.
#[test]
fn mics_and_scenery_travel_with_the_project() {
    let decor = b"une scene en GLB";
    let mut scene = scene();
    scene.mics = serde_json::from_value(serde_json::json!([{"id": "m", "name": "Régie", "x": 25.0, "y": 0.0, "z": 1.7}])).unwrap();
    let placed = |file: &str| serde_json::json!([{"id": "d", "name": "Scène", "file": file, "unitMm": 1000.0,
        "tiltDeg": [90.0, 0.0], "x": -4.0, "y": 0.0, "z": 0.0, "azimuthDeg": 0.0, "opacity": 0.5}]);
    scene.scenery = serde_json::from_value(placed(&fingerprint(decor))).unwrap();
    let send = |scene: &Scene| {
        let mut out = Cursor::new(Vec::new());
        write(&mut out, scene, |hash| Ok((hash == fingerprint(decor)).then(|| decor.to_vec()))).unwrap();
        out.into_inner()
    };
    let mut kept = Vec::new();
    let opened = read(Cursor::new(send(&scene)), "brouillon", |hash, bytes| {
        kept.push((hash.to_string(), bytes.to_vec()));
        Ok(())
    })
    .unwrap();
    assert_eq!((opened, kept), (scene.clone(), vec![(fingerprint(decor), decor.to_vec())]));
    scene.scenery = serde_json::from_value(placed("../../x")).unwrap();
    assert!(read_scene(&send(&scene), "x").unwrap_err().contains("empreinte invalide"));
}

/// Un objet 3D emporte son matériau ; celui que plus rien ne cite s'en va.
#[test]
fn materials_follow_the_objects_made_of_them() {
    let mut library = library();
    library.materials = vec![asset!("src-tauri/assets/materials/beton.json"), asset!("src-tauri/assets/materials/bache.json")];
    let mut project = equipped();
    let object = |material: serde_json::Value| serde_json::json!([{"id": "m", "name": "Mur", "file": fingerprint(b"x"), "unitMm": 1000.0,
        "tiltDeg": [0.0, 0.0], "x": 0.0, "y": 0.0, "z": 0.0, "azimuthDeg": 0.0, "opacity": 1.0, "materialId": material, "wallMm": 200.0}]);
    project.scenery = serde_json::from_value(object("beton".into())).unwrap();
    project.equipment.complete(&Needs::of(&project), &library, folder).unwrap();
    assert_eq!(project.equipment.materials, library.materials[..1]);
    project.check().unwrap();

    library.materials[0].absorption[0] = 0.5;
    let found = project.equipment.differences(&library, folder).unwrap();
    assert!(found.iter().any(|d| d.id == "beton" && d.parts == ["fiche"] && !d.affects_loads));
    project.equipment.update(&["beton".into()], &library, folder).unwrap();
    assert_eq!(project.equipment.materials, library.materials[..1]);

    project.scenery[0].wall_mm = Some(-1.0);
    assert!(project.check().unwrap_err().contains("épaisseur"));
    project.scenery = serde_json::from_value(object(serde_json::Value::Null)).unwrap();
    project.equipment.prune(&Needs::of(&project), &library);
    assert!(project.equipment.materials.is_empty());
}

#[test]
fn a_newer_library_changes_nothing_until_asked() {
    let mut project = equipped();
    let mut newer = library();
    newer.speakers[0].mechanical.mass_kg += 10.0;
    let extra: BumperBarModel = BumperBarModel { id: "autre-barre".into(), ..newer.bumper_bars[0].clone() };
    newer.bumper_bars.insert(0, extra);

    let before = project.equipment.clone();
    project.equipment.complete(&Needs::of(&project), &newer, folder).unwrap();
    assert_eq!(project.equipment, before);

    let found = project.equipment.differences(&newer, folder).unwrap();
    let seen: Vec<_> = found.iter().map(|d| (d.id.as_str(), d.parts.clone(), d.affects_loads)).collect();
    assert_eq!(seen, [(ISOPHASE, vec!["fiche"], true), ("sa303-bumper", vec!["barre de déport"], true)]);

    project.equipment.update(&[ISOPHASE.into()], &newer, folder).unwrap();
    assert_eq!(project.equipment.speakers[0], newer.speakers[0]);
    assert_eq!(project.equipment.bumper_bars, before.bumper_bars);
    project.equipment.update(&["sa303-bumper".into()], &newer, folder).unwrap();
    assert!(project.equipment.differences(&newer, folder).unwrap().is_empty());
}

#[test]
fn a_brand_alone_is_not_a_difference() {
    let project = equipped();
    let mut renamed = library();
    renamed.speakers[0].brand = "Autre".into();
    renamed.bumpers[0].brand = "Autre".into();
    renamed.bumper_bars[0].brand = "Autre".into();
    assert!(project.equipment.differences(&renamed, folder).unwrap().is_empty());
}

#[test]
fn updating_the_sheet_alone_keeps_the_light_model() {
    let mut e = equipped().equipment;
    let raw = |id: &str| {
        let mut f = folder(id)?;
        if let Some(Folder { mesh: Some(m), data, .. }) = &mut f {
            m.light = None;
            data.mesh.as_mut().unwrap().file = "autre-nom.glb".into();
        }
        Ok(f)
    };
    assert!(e.differences(&library(), raw).unwrap().is_empty());
    e.update(&[ISOPHASE.into()], &library(), raw).unwrap();
    assert_eq!(e.folder(ISOPHASE).unwrap().mesh.as_ref().unwrap().light, Some(fingerprint(MESH)));
}

#[test]
fn only_what_the_library_also_has_is_dropped_when_unused() {
    let mut e = equipped().equipment;
    let mine = SpeakerModel { id: "recue".into(), ..e.speakers[0].clone() };
    let bumper = BumperModel { id: "recu".into(), ..e.bumpers[0].clone() };
    e.speakers.push(mine);
    e.bumpers.push(bumper);
    e.prune(&Needs::default(), &library());
    assert_eq!(e.speakers.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["recue"]);
    assert_eq!(e.bumpers.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["recu"]);
    assert!(e.folders.is_empty() && e.targets.is_empty());
}

#[test]
fn a_foreign_or_hostile_file_is_refused() {
    let refused = |raw: &[u8]| read_scene(raw, "x").unwrap_err();
    assert!(refused(b"{}").contains("pas un projet"));
    assert!(refused(b"PK pas une archive").contains("abîmé"));
    let archive = |json: String, file: Option<(&str, &[u8])>| {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("project.json", options).unwrap();
        zip.write_all(json.as_bytes()).unwrap();
        if let Some((path, bytes)) = file {
            zip.start_file(path, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    };
    let json = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut v = serde_json::json!({"format": "grappe", "version": 1, "scene": equipped()});
        edit(&mut v);
        v.to_string()
    };
    assert!(read_scene(&archive(json(&|_| ()), None), "x").is_ok());
    assert!(refused(&archive(json(&|v| v["format"] = "autre".into()), None)).contains("pas un projet"));
    assert!(refused(&archive(json(&|v| v["version"] = 2.into()), None)).contains("plus récente"));
    refused(&archive(json(&|v| v["scene"]["id"] = "../../s".into()), None));
    refused(&archive(json(&|v| v["scene"]["equipment"]["targets"][0]["id"] = "../../t".into()), None));
    let light = "/scene/equipment/folders/0/mesh/light";
    refused(&archive(json(&|v| *v.pointer_mut(light).unwrap() = "../../x".into()), None));
    let path = format!("files/{}", fingerprint(MESH));
    assert!(refused(&archive(json(&|_| ()), Some((&path, b"autre contenu")))).contains("a changé"));
}

#[test]
fn a_reduced_set_predicts_the_same_and_loses_only_its_full_curves() {
    let raw: &[u8] = include_bytes!("../../../pieces/sa303/speaker-data/sa303-isophase/measurements/guide-isophase-horizontal.set");
    let mut full = Reader::open(Cursor::new(raw)).unwrap();
    let small = full.reduced(false).unwrap();
    assert!(small.len() < raw.len());
    let mut reduced = Reader::open(Cursor::new(&small)).unwrap();
    assert_eq!(reduced.mics().unwrap(), full.mics().unwrap());
    let (a, b) = (reduced.levels().unwrap(), full.levels().unwrap());
    assert_eq!((a.frequencies_hz, a.db), (b.frequencies_hz, b.db));
    assert!(full.response(0, false).is_ok());
    assert!(reduced.response(0, false).unwrap_err().contains("réduit"));
    assert_eq!(reduced.reduced(false).unwrap(), small);
}
