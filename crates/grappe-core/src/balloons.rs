//! Le ballon que l'application fabrique pour chaque enceinte, à partir de sa fiche et de ses
//! relevés. La prédiction ne lit que des ballons : une enceinte qui n'en a pas, ou dont la
//! fiche a changé depuis, en reçoit un.

use crate::equipment::{fingerprint, Equipment, Folder};
use crate::view::{in_balloon, Subject};
use glam::DVec3;
use grappe_acoustics::source::{PlacedSource, Radiator};
use grappe_acoustics::air::Atmosphere;
use grappe_acoustics::{Balloons, Directivity};
use grappe_loudspeaker::set::Levels;
use grappe_loudspeaker::{BalloonFile, MeasurementSet, Mic, SpeakerData};
use std::collections::BTreeMap;

impl Subject<'_> {
    /// Fabrique le ballon et sa description, prête pour le dossier de l'enceinte.
    pub fn make_balloon(
        &self,
        data: &SpeakerData,
        open: impl FnMut(&MeasurementSet) -> Result<(Vec<Mic>, Levels), String>,
    ) -> Result<(BalloonFile, Vec<u8>), String> {
        let bytes = self.balloon(data, open)?;
        let measured = data.measurements.iter().any(in_balloon);
        let file = BalloonFile {
            // Le même contenu garde le même nom : le refaire n'encombre pas le dossier.
            file: format!("balloons-{}.grain", &fingerprint(&bytes)[..16]),
            source: if measured { "Fabriqué, fiche et relevés" } else { "Fabriqué d'après la fiche" }.into(),
            variant: None,
            variants: Vec::new(),
            band_hz: Directivity::read(&bytes)?.band_hz(),
            synthetic: data.measurements.iter().any(|m| in_balloon(m) && m.simulated),
            made_from: Some(self.balloon_basis(data)?),
        };
        Ok((file, bytes))
    }

    /// Il manque un ballon à ce dossier, ou le sien a été fabriqué d'une autre fiche ou
    /// d'autres relevés. Un ballon importé n'est jamais à refaire. Une fiche incomplète n'en a
    /// pas : elle porte déjà son erreur là où elle est posée.
    pub fn wants_balloon(&self, data: &SpeakerData) -> bool {
        let Ok(basis) = self.balloon_basis(data) else { return false };
        data.balloons.as_ref().is_none_or(|b| b.made_from.as_ref().is_some_and(|m| *m != basis))
    }
}

/// Pas de la grille dessinée. Les lobes d'un guide de 0,5 m font 4° à 10 kHz.
const PLATEAU_STEP_DEG: usize = 2;
const ROLL_STEP_DEG: usize = 5;
/// Près de l'horizontale, tous les degrés : c'est là que se voit la hauteur d'un guide, de côté.
const fn is_drawn(roll_deg: usize) -> bool {
    let from_horizontal = roll_deg % 180;
    roll_deg % ROLL_STEP_DEG == 0 || from_horizontal < 10 || from_horizontal > 170
}
/// Trop loin sous sa bande la plus forte, une enceinte ne joue plus : dessiner sa forme
/// ferait croire le contraire.
const SILENT_DB: f32 = 48.0;

fn drawn_positions(distance_m: f64) -> Vec<Mic> {
    let mic = |plateau: usize, roll: usize| Mic { plateau_deg: plateau as f64, roll_deg: roll as f64, distance_m };
    let around = (PLATEAU_STEP_DEG..180).step_by(PLATEAU_STEP_DEG)
        .flat_map(|p| (0..360).filter(|r| is_drawn(*r)).map(move |r| mic(p, r)));
    std::iter::once(mic(0, 0)).chain(around).chain([mic(180, 0)]).collect()
}

impl Subject<'_> {
    /// Ce que la prédiction lit de ces ballons sur une sphère autour du centre de la face avant :
    /// le ballon importé d'abord, le fabriqué ailleurs. Niveaux ramenés à 1 m, sans
    /// l'absorption de l'air, dans les seules bandes où l'enceinte joue.
    pub fn radiation(&self, balloons: &Balloons, distance_m: f64) -> Result<(Vec<Mic>, Levels), String> {
        // Dedans, il n'y a pas de sphère à dessiner ; au-delà, plus rien ne change.
        if !(1.0..=1000.0).contains(&distance_m) {
            return Err("distance hors domaine : 1 à 1000 m".into());
        }
        let (pattern, band_hz) = self.pattern()?;
        let front = self.front_mm() / 1000.0;
        let source = PlacedSource {
            origin: front, center: DVec3::ZERO, forward: DVec3::X, up: DVec3::Z, balloons, pattern, gain: 1.0, delay_s: 0.0, band_hz,
        };
        let speed = Atmosphere::default().speed_of_sound();
        let mics = drawn_positions(distance_m);
        let points: Vec<DVec3> = mics.iter().map(|m| front + m.direction() * distance_m).collect();
        // Les mêmes fréquences que la table des ballons.
        let hz: Vec<f64> = (-136..=104).map(|k| 1000.0 * 2f64.powf(f64::from(k) / 24.0)).collect();
        let mut db = vec![0f32; hz.len() * points.len()];
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let lines = hz.len().div_ceil(threads);
        std::thread::scope(|scope| {
            for (hz, db) in hz.chunks(lines).zip(db.chunks_mut(lines * points.len())) {
                let points = &points;
                scope.spawn(move || {
                    for (f, row) in hz.iter().zip(db.chunks_mut(points.len())) {
                        let radiator = Radiator::new(source, *f, speed, 0.0);
                        for (p, out) in points.iter().zip(row) {
                            let energy = radiator.pressure(*p).norm_sqr() * distance_m * distance_m;
                            *out = (10.0 * energy.max(1e-20).log10()) as f32;
                        }
                    }
                });
            }
        });
        let strongest: Vec<f32> = db.chunks(points.len()).map(|b| b.iter().copied().fold(f32::NEG_INFINITY, f32::max)).collect();
        let floor = strongest.iter().copied().fold(f32::NEG_INFINITY, f32::max) - SILENT_DB;
        let plays = |s: &f32| *s >= floor;
        let first = strongest.iter().position(plays).unwrap_or(0);
        let last = strongest.iter().rposition(plays).unwrap_or(hz.len() - 1);
        let levels = Levels {
            frequencies_hz: hz[first..=last].iter().map(|f| *f as f32).collect(),
            positions: points.len(),
            db: db[first * points.len()..(last + 1) * points.len()].to_vec(),
            phases_deg: None,
        };
        Ok((mics, levels))
    }
}

impl Equipment {
    /// Les enceintes du projet, volées ou posées.
    pub fn subjects(&self) -> impl Iterator<Item = Subject<'_>> {
        self.speakers.iter().map(Subject::Speaker).chain(self.cabinets.iter().map(Subject::Cabinet))
    }

    /// Donne un ballon à chaque enceinte qui en attend un : c'est ainsi qu'un projet d'avant
    /// les ballons se convertit. `kept` dit si un fichier embarqué est toujours là ; `make`
    /// fabrique le ballon d'un dossier et rend l'empreinte sous laquelle il est rangé. Rend ce
    /// qui a échoué, une phrase chacun.
    pub fn give_balloons(
        &mut self,
        kept: impl Fn(&str) -> bool,
        mut make: impl FnMut(&Subject, &SpeakerData, &BTreeMap<String, String>) -> Result<(BalloonFile, String), String>,
    ) -> Vec<String> {
        let (mut done, mut problems) = (Vec::new(), Vec::new());
        for subject in self.subjects() {
            let mut folder = self.folder(subject.id()).cloned()
                .unwrap_or_else(|| Folder { data: subject.new_data(), sets: BTreeMap::new(), mesh: None, balloons: None });
            let made = folder.data.balloons.as_ref().is_some_and(|b| b.made_from.is_some());
            let lost = made && !folder.balloons.as_deref().is_some_and(&kept);
            if !lost && !subject.wants_balloon(&folder.data) {
                continue;
            }
            match make(&subject, &folder.data, &folder.sets) {
                Ok((file, hash)) => {
                    (folder.data.balloons, folder.balloons) = (Some(file), Some(hash));
                    done.push(folder);
                }
                Err(e) => problems.push(format!("{} : {e}", subject.name())),
            }
        }
        for folder in done {
            match self.folders.iter_mut().find(|f| f.data.speaker_id == folder.data.speaker_id) {
                Some(mine) => *mine = folder,
                None => self.folders.push(folder),
            }
        }
        problems
    }
}
