//! La conversion d'un projet d'avant les ballons, et ce qui rend un ballon périmé.

use grappe_acoustics::air::Atmosphere;
use grappe_acoustics::model::Model;
use grappe_acoustics::{Balloons, Directivity};
use grappe_core::cabinet::CabinetModel;
use grappe_core::equipment::{fingerprint, Equipment, Folder};
use grappe_core::speaker::SpeakerModel;
use grappe_core::view::Subject;
use grappe_loudspeaker::directivity::directivity;
use grappe_loudspeaker::set::{Levels, Reader};
use grappe_loudspeaker::{BalloonFile, MeasurementSet, SpeakerData, Symmetry};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

fn asset(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/assets").join(path)
}

fn read<T: serde::de::DeserializeOwned>(path: &str) -> T {
    serde_json::from_slice(&std::fs::read(asset(path)).unwrap()).unwrap()
}

fn shipped(id: &str) -> (SpeakerModel, SpeakerData) {
    (read(&format!("speakers/{id}.json")), read(&format!("speaker-data/{id}/speaker.json")))
}

fn sub() -> CabinetModel {
    serde_json::from_value(json!({
        "id": "sub", "name": "Sub", "kind": "subwoofer", "width": 1200.0, "height": 600.0, "depth": 900.0, "massKg": 100.0,
        "bandHz": [30.0, 100.0], "coverageHorizontalDeg": 360.0, "coverageVerticalDeg": 360.0,
    })).unwrap()
}

/// Un projet d'avant les ballons : une SA303 avec ses relevés, l'autre sans dossier, un sub.
fn old_project() -> Equipment {
    let ((isophase, data), (cca, _)) = (shipped("sa303-isophase"), shipped("sa303-cca"));
    let sets = data.measurements.iter().map(|m| (m.id.clone(), fingerprint(m.id.as_bytes()))).collect();
    let folder = Folder { data: SpeakerData { mesh: None, ..data }, sets, mesh: None, balloons: None };
    Equipment { speakers: vec![isophase, cca], cabinets: vec![sub()], folders: vec![folder], ..Default::default() }
}

/// Convertit comme l'application, et compte ce qu'elle a fabriqué.
fn convert(equipment: &mut Equipment, files: &mut HashMap<String, Vec<u8>>) -> usize {
    let mut made = 0;
    let known: Vec<String> = files.keys().cloned().collect();
    let problems = equipment.give_balloons(|hash| known.iter().any(|k| k == hash), |subject, data, _| {
        made += 1;
        let (file, bytes) = subject.make_balloon(data, |set: &MeasurementSet| {
            let path = asset(&format!("speaker-data/{}/measurements/{}.set", subject.id(), set.id));
            let mut file = Reader::open(std::fs::File::open(path).unwrap())?;
            file.for_balloon(set)
        })?;
        let hash = fingerprint(&bytes);
        files.insert(hash.clone(), bytes);
        Ok((file, hash))
    });
    assert!(problems.is_empty(), "{problems:?}");
    made
}

#[test]
fn an_old_project_gets_a_balloon_for_each_speaker_once() {
    let (mut project, mut files) = (old_project(), HashMap::new());
    let before = project.clone();
    assert_eq!(convert(&mut project, &mut files), 3);
    for subject in project.subjects() {
        let folder = project.folder(subject.id()).unwrap();
        folder.data.check().unwrap();
        let notes = Directivity::read(&files[folder.balloons.as_ref().unwrap()]).unwrap().notes().join("\n");
        assert_eq!(notes.contains("recalée sur le relevé"), subject.id() == "sa303-isophase", "{notes}");
    }
    // Rien d'autre ne change, et les fichiers partent avec le projet.
    assert_eq!((&project.speakers, &project.cabinets), (&before.speakers, &before.cabinets));
    assert_eq!(project.folder("sa303-isophase").unwrap().data.measurements, before.folders[0].data.measurements);
    assert!(files.keys().all(|hash| project.files().contains(hash.as_str())));
    let raw = serde_json::to_string(&project).unwrap();
    let mut again: Equipment = serde_json::from_str(&raw).unwrap();
    again.check().unwrap();
    assert_eq!(convert(&mut again, &mut files), 0, "relu, il n'y a plus rien à convertir");
    // Un fichier perdu est refait à l'identique.
    let hash = project.folder("sub").unwrap().balloons.clone().unwrap();
    files.remove(&hash);
    assert_eq!(convert(&mut again, &mut files), 1);
    assert_eq!(again, project);
}

#[test]
fn only_what_changed_is_made_again_and_an_imported_balloon_stays() {
    let (mut project, mut files) = (old_project(), HashMap::new());
    convert(&mut project, &mut files);
    let library = project.clone();
    project.cabinets[0].band_hz = [35.0, 120.0];
    project.speakers[1].name = "Autre nom".into();
    let old = project.folder("sub").unwrap().balloons.clone();
    assert_eq!(convert(&mut project, &mut files), 1);
    assert_ne!(project.folder("sub").unwrap().balloons, old);
    // Le ballon suit la fiche : elle seule diffère de la bibliothèque.
    let differences = project.differences(&library, |id| Ok(library.folder(id).cloned())).unwrap();
    assert!(differences.iter().all(|d| d.parts == ["fiche"]), "{differences:?}");

    let imported = BalloonFile { source: "relevé.grain".into(), made_from: None, ..project.folder("sub").unwrap().data.balloons.clone().unwrap() };
    let folder = project.folders.iter_mut().find(|f| f.data.speaker_id == "sub").unwrap();
    folder.data.balloons = Some(imported.clone());
    project.cabinets[0].band_hz = [40.0, 90.0];
    assert_eq!(convert(&mut project, &mut files), 0);
    assert_eq!(project.folder("sub").unwrap().data.balloons, Some(imported));
}

/// Une fiche incomplète n'arrête pas les autres ; une fabrication ratée se dit.
#[test]
fn a_failure_is_reported_and_does_not_stop_the_others() {
    let mut project = old_project();
    project.speakers[1].acoustics.directivity_horizontal = 0.0;
    let problems = project.give_balloons(|_| true, |subject, data, _: &BTreeMap<_, _>| {
        let (file, bytes) = subject.make_balloon(data, |_| Err("relevé perdu".into()))?;
        Ok((file, fingerprint(&bytes)))
    });
    assert_eq!(problems, ["SA303-ISOPHASE : relevé perdu"]);
    assert!(project.folder("sub").unwrap().balloons.is_some());
    assert!(project.folder("sa303-cca").is_none());
}

/// Changer la fiche ou un relevé périme le ballon ; renommer l'enceinte, non.
#[test]
fn a_balloon_knows_what_it_was_made_from() {
    let (model, data) = shipped("sa303-isophase");
    let basis = |m: &SpeakerModel, d: &SpeakerData| Subject::Speaker(m).balloon_basis(d).unwrap();
    let first = basis(&model, &data);
    assert_eq!(first, basis(&SpeakerModel { id: "x".into(), name: "Autre".into(), ..model.clone() }, &data));
    let mut wider = model.clone();
    wider.acoustics.directivity_horizontal = 110.0;
    assert_ne!(first, basis(&wider, &data));
    let mut fewer = data.clone();
    fewer.measurements.pop();
    assert_ne!(first, basis(&model, &fewer));
}

/// Ce que l'éditeur dessine est ce que la prédiction lit : la forme change avec la distance,
/// une enceinte sort de ses bandes muettes, un ballon importé passe devant.
/// Le ballon du CCA, tranche par tranche, garde l'ouverture horizontale de sa fiche.
#[test]
fn a_curved_guide_does_not_widen_in_the_treble() {
    let (cca, _) = shipped("sa303-cca");
    let guide = Subject::Speaker(&cca);
    let (_, bytes) = guide.make_balloon(&guide.new_data(), |_| Err("aucun relevé".into())).unwrap();
    let balloons = Balloons { imported: None, made: Arc::new(Directivity::read(&bytes).unwrap()) };
    for distance in [3.0, 1000.0] {
        let (mics, levels) = guide.radiation(&balloons, distance).unwrap();
        let row = levels.band(levels.frequencies_hz.iter().position(|f| *f > 15_900.0).unwrap());
        for plateau in [30.0, 60.0, 90.0] {
            let i = mics.iter().position(|m| m.plateau_deg == plateau && m.roll_deg == 0.0).unwrap();
            let law = -3.0 * (plateau / 45.0).powi(2);
            let off = f64::from(row[i] - row[0]);
            assert!((off - law).abs() < 0.3, "{plateau}° à {distance} m : {off:.2} dB pour {law:.2}");
        }
    }
}

#[test]
fn the_drawn_balloon_is_the_one_the_prediction_reads() {
    let (isophase, _) = shipped("sa303-isophase");
    let made = |s: &Subject| {
        let (_, bytes) = s.make_balloon(&s.new_data(), |_| Err("aucun relevé".into())).unwrap();
        Arc::new(Directivity::read(&bytes).unwrap())
    };
    let guide = Subject::Speaker(&isophase);
    let balloons = Balloons { imported: None, made: made(&guide) };
    let (mics, far) = guide.radiation(&balloons, 1000.0).unwrap();
    let (_, near) = guide.radiation(&balloons, 3.0).unwrap();
    let shape = directivity(mics.clone(), &far.simplified(3).unwrap(), Symmetry::None);
    assert_eq!(shape.triangles.len() / 3, 2 * 90 * (72 + 4 * 8), "une surface fermée");
    assert_eq!((shape.on_axis, shape.cuts.len()), (0, 2));
    let band = |l: &Levels, f: f32| (0..l.frequencies_hz.len()).min_by(|a, b| (l.frequencies_hz[*a] - f).abs().total_cmp(&(l.frequencies_hz[*b] - f).abs())).unwrap();
    let at = |plateau: f64, roll: f64| mics.iter().position(|m| m.plateau_deg == plateau && m.roll_deg == roll).unwrap();
    // Juste, à chaque distance, contre le modèle exact du guide ; et le lobe n'est pas le même.
    let (pattern, band_hz) = guide.pattern().unwrap();
    let mut off = [0.0; 2];
    for (off, (levels, distance)) in off.iter_mut().zip([(&near, 3.0), (&far, 1000.0)]) {
        let b = band(levels, 8000.0);
        let model = Model::new(pattern, band_hz, f64::from(levels.frequencies_hz[b]), Atmosphere::default().speed_of_sound());
        for i in [0, at(2.0, 90.0), at(4.0, 90.0), at(30.0, 0.0)] {
            let exact = 10.0 * (model.pressure(mics[i].direction() * distance).norm_sqr() * distance * distance).log10();
            let drawn = f64::from(levels.band(b)[i]);
            assert!((drawn - exact).abs() < 0.3, "{:?} à {distance} m : {drawn:.2} dB, attendu {exact:.2}", mics[i]);
        }
        *off = levels.band(b)[at(4.0, 90.0)] - levels.band(b)[0];
    }
    assert!(off[0] > off[1] + 3.0, "à 4° en haut : {off:?} dB");

    let cabinet = sub();
    let sub = Subject::Cabinet(&cabinet);
    let (_, levels) = sub.radiation(&Balloons { imported: None, made: made(&sub) }, 1000.0).unwrap();
    let last = levels.frequencies_hz[levels.frequencies_hz.len() - 1];
    assert!((200.0..600.0).contains(&last), "un sub coupé à 100 Hz s'arrête à {last} Hz");
    let b = levels.band(band(&levels, 63.0));
    assert!(b.iter().all(|l| (l - b[0]).abs() < 0.1), "omnidirectionnel");

    // Le ballon du sub, donné comme importé, l'emporte sur celui du guide.
    let mixed = Balloons { imported: Some(made(&sub)), made: balloons.made.clone() };
    let (_, levels) = guide.radiation(&mixed, 1000.0).unwrap();
    let b = levels.band(band(&levels, 63.0));
    assert!(b.iter().all(|l| (l - b[0]).abs() < 0.1));
    assert!(guide.radiation(&balloons, 0.2).is_err());
}
