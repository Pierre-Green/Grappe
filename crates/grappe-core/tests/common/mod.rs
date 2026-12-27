//! Les ballons d'un catalogue, fabriqués d'après ses fiches comme le fait l'application.
#![allow(dead_code)]

use grappe_acoustics::{BalloonLibrary, Balloons, Directivity};
use grappe_core::cabinet::CabinetModel;
use grappe_core::speaker::SpeakerModel;
use grappe_core::view::Subject;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Une fiche incomplète n'a pas de ballon : elle porte son erreur là où elle est posée.
pub fn balloons(speakers: &[SpeakerModel], cabinets: &[CabinetModel]) -> BalloonLibrary {
    static KNOWN: OnceLock<Mutex<HashMap<String, Balloons>>> = OnceLock::new();
    let mut known = KNOWN.get_or_init(Default::default).lock().unwrap();
    let mut out = BalloonLibrary::default();
    for s in speakers.iter().map(Subject::Speaker).chain(cabinets.iter().map(Subject::Cabinet)) {
        let data = s.new_data();
        let Ok(basis) = s.balloon_basis(&data) else { continue };
        let one = known.entry(format!("{} {basis}", s.id())).or_insert_with(|| {
            let (_, bytes) = s.make_balloon(&data, |_| Err("aucun relevé".into())).unwrap();
            Balloons { imported: None, made: Arc::new(Directivity::read(&bytes).unwrap()) }
        });
        out.speakers.insert(s.id().into(), one.clone());
    }
    out
}
