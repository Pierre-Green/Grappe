//! Le dossier d'une prise : ce qui est prévu, et ce qui est déjà fait.
//!
//! ```text
//! captures/<identifiant>/
//!   capture.json     positions, sweep, fréquence d'échantillonnage
//!   impulses.f32     une fiche de taille fixe par position
//! ```
//!
//! Chaque position est écrite dès qu'elle est prise. Une coupure de courant après
//! six heures ne coûte qu'elle, et la réponse brute reste là une fois le relevé
//! enregistré.

use super::impulse::{kept, Impulse, Window};
use super::sweep::Sweep;
use grappe_loudspeaker::set::{Levels, Meter, Set};
use grappe_loudspeaker::Mic;
use realfft::RealFftPlanner;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const FORMAT_VERSION: u32 = 1;
/// En tête de fiche : faite, début, retard mesuré, écart dB SPL, crête, réserve.
const HEAD: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Le micro est déplacé à la main.
    Points,
    /// Un banc fait la série.
    Bench,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capture {
    pub format_version: u32,
    pub id: String,
    pub mode: Mode,
    pub origin_id: String,
    /// Rien n'a été entendu : enceinte et banc sont calculés.
    pub simulated: bool,
    pub sample_rate_hz: f64,
    pub sweep: Sweep,
    pub mics: Vec<Mic>,
}

/// Une prise ouverte.
pub struct Store {
    folder: PathBuf,
    pub capture: Capture,
    /// Positions déjà faites.
    pub done: Vec<bool>,
}

fn failed(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{} : {e}", path.display())
}

impl Store {
    pub fn create(folder: &Path, capture: Capture) -> Result<Self, String> {
        capture.sweep.check(capture.sample_rate_hz)?;
        if !(8_000.0..=384_000.0).contains(&capture.sample_rate_hz) {
            return Err("fréquence d'échantillonnage hors domaine".into());
        }
        if capture.mics.is_empty() || !capture.mics.iter().all(Mic::check) {
            return Err("positions de micro absentes ou hors domaine".into());
        }
        fs::create_dir_all(folder).map_err(failed(folder))?;
        let store = Self { folder: folder.into(), done: vec![false; capture.mics.len()], capture };
        // Vide, sans rien écrire : une fiche à zéro n'est pas faite.
        File::create(store.impulses()).and_then(|f| f.set_len(store.place(store.done.len()))).map_err(failed(folder))?;
        store.write_capture()?;
        Ok(store)
    }

    pub fn open(folder: &Path) -> Result<Self, String> {
        let path = folder.join("capture.json");
        let raw = fs::read_to_string(&path).map_err(failed(&path))?;
        let capture: Capture = serde_json::from_str(&raw).map_err(|e| format!("{} illisible : {e}", path.display()))?;
        if capture.format_version != FORMAT_VERSION || !(8_000.0..=384_000.0).contains(&capture.sample_rate_hz) {
            return Err(format!("{} : prise d'une autre version", path.display()));
        }
        let mut store = Self { folder: folder.into(), done: vec![false; capture.mics.len()], capture };
        let path = store.impulses();
        let mut file = File::open(&path).map_err(failed(&path))?;
        if file.metadata().map_err(failed(&path))?.len() != store.place(store.done.len()) {
            return Err(format!("{} : taille inattendue", path.display()));
        }
        for i in 0..store.done.len() {
            let mut flag = [0; 4];
            file.seek(SeekFrom::Start(store.place(i))).and_then(|_| file.read_exact(&mut flag)).map_err(failed(&path))?;
            store.done[i] = f32::from_le_bytes(flag) == 1.0;
        }
        Ok(store)
    }

    fn impulses(&self) -> PathBuf {
        self.folder.join("impulses.f32")
    }

    fn record(&self) -> usize {
        HEAD + kept(self.capture.sample_rate_hz)
    }

    /// Début de la fiche d'une position, octets.
    fn place(&self, position: usize) -> u64 {
        (position * self.record() * 4) as u64
    }

    fn write_capture(&self) -> Result<(), String> {
        let path = self.folder.join("capture.json");
        let draft = self.folder.join("capture.json.tmp");
        let raw = serde_json::to_vec_pretty(&self.capture).map_err(|e| e.to_string())?;
        fs::write(&draft, raw).and_then(|()| fs::rename(&draft, &path)).map_err(failed(&path))
    }

    pub fn put(&mut self, position: usize, take: &Impulse) -> Result<(), String> {
        if position >= self.done.len() || take.samples.len() != kept(self.capture.sample_rate_hz) {
            return Err("cette prise ne va pas avec le dossier ouvert".into());
        }
        let head = [
            1.0,
            0.0,
            f32::from(u8::from(take.timed)),
            take.spl_offset_db.map_or(f32::NAN, |v| v as f32),
            take.recorded_dbfs as f32,
            0.0,
        ];
        let mut bytes: Vec<u8> = head.iter().flat_map(|v| v.to_le_bytes()).collect();
        // En double précision : à 4 m, un f32 perdrait déjà un peu de phase.
        bytes.extend(take.start_s.to_le_bytes());
        bytes.extend(take.samples.iter().flat_map(|v| v.to_le_bytes()));
        let path = self.impulses();
        let write = |file: &mut File| -> std::io::Result<()> {
            // La marque « faite » vient en dernier.
            file.seek(SeekFrom::Start(self.place(position)))?;
            file.write_all(&[0; 4])?;
            file.write_all(&bytes[4..])?;
            file.seek(SeekFrom::Start(self.place(position)))?;
            file.write_all(&bytes[..4])?;
            file.sync_data()
        };
        OpenOptions::new().write(true).open(&path).and_then(|mut f| write(&mut f)).map_err(failed(&path))?;
        self.done[position] = true;
        Ok(())
    }

    pub fn take(&self, position: usize) -> Result<Option<Impulse>, String> {
        if !self.done.get(position).copied().unwrap_or(false) {
            return Ok(None);
        }
        let path = self.impulses();
        let mut file = File::open(&path).map_err(failed(&path))?;
        self.read(&mut file, position).map(Some).map_err(failed(&path))
    }

    fn read(&self, file: &mut File, position: usize) -> std::io::Result<Impulse> {
        let mut bytes = vec![0; self.record() * 4];
        file.seek(SeekFrom::Start(self.place(position)))?;
        file.read_exact(&mut bytes)?;
        let at = |i: usize| f32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().expect("4 octets"));
        Ok(Impulse {
            start_s: f64::from_le_bytes(bytes[24..32].try_into().expect("8 octets")),
            timed: at(2) == 1.0,
            spl_offset_db: Some(f64::from(at(3))).filter(|v| v.is_finite()),
            recorded_dbfs: at(4).into(),
            samples: (HEAD..self.record()).map(at).collect(),
        })
    }

    /// Remplace la liste des positions. Chacune dit de quelle ancienne vient sa
    /// prise : corriger un angle après coup ne la perd pas.
    pub fn arrange(&mut self, positions: &[(Mic, Option<usize>)]) -> Result<(), String> {
        if positions.is_empty() || !positions.iter().all(|p| p.0.check()) {
            return Err("positions de micro absentes ou hors domaine".into());
        }
        let same = positions.len() == self.done.len() && positions.iter().enumerate().all(|(i, p)| p.1.is_none_or(|o| o == i) && (p.1.is_some() || !self.done[i]));
        if !same {
            let path = self.impulses();
            let draft = self.folder.join("impulses.f32.tmp");
            let mut out = File::create(&draft).map_err(failed(&draft))?;
            out.set_len(self.place(positions.len())).map_err(failed(&draft))?;
            let mut from = File::open(&path).map_err(failed(&path))?;
            let mut done = vec![false; positions.len()];
            let mut bytes = vec![0; self.record() * 4];
            for (i, (_, old)) in positions.iter().enumerate() {
                let Some(old) = old.filter(|o| self.done.get(*o) == Some(&true)) else { continue };
                from.seek(SeekFrom::Start(self.place(old))).and_then(|_| from.read_exact(&mut bytes)).map_err(failed(&path))?;
                out.seek(SeekFrom::Start(self.place(i))).and_then(|_| out.write_all(&bytes)).map_err(failed(&draft))?;
                done[i] = true;
            }
            fs::rename(&draft, &path).map_err(failed(&path))?;
            self.done = done;
        }
        self.capture.mics = positions.iter().map(|p| p.0).collect();
        self.write_capture()
    }

    pub fn window(&self, after_s: f64) -> Result<Window, String> {
        let s = &self.capture.sweep;
        Window::new(self.capture.sample_rate_hz, after_s, [s.from_hz, s.to_hz])
    }

    /// Lit toutes les prises, sur tous les cœurs, et range leurs spectres.
    fn spectra(&self, window: &Window, each: impl Fn(usize, &[[f32; 2]]) + Sync) -> Result<(), String> {
        let positions: Vec<usize> = (0..self.done.len()).filter(|i| self.done[*i]).collect();
        let workers = std::thread::available_parallelism().map_or(4, usize::from);
        let path = self.impulses();
        std::thread::scope(|scope| {
            let handles: Vec<_> = positions
                .chunks(positions.len().div_ceil(workers).max(1))
                .map(|part| {
                    let (each, path) = (&each, &path);
                    scope.spawn(move || -> std::io::Result<()> {
                        let mut file = File::open(path)?;
                        let mut planner = RealFftPlanner::new();
                        for i in part {
                            let take = self.read(&mut file, *i)?;
                            each(*i, &window.spectrum(&mut planner, &take, self.capture.mics[*i].distance_m));
                        }
                        Ok(())
                    })
                })
                .collect();
            handles.into_iter().try_for_each(|h| h.join().expect("lecture d'une prise"))
        })
        .map_err(failed(&path))
    }

    pub fn levels(&self, window: &Window) -> Result<Levels, String> {
        let meter = Meter::new(&window.frequencies_hz());
        let levels = std::sync::Mutex::new(Levels::empty(&meter, self.done.len()));
        self.spectra(window, |i, s| levels.lock().expect("aucun calcul ne panique").put(&meter, i, s))?;
        Ok(levels.into_inner().expect("aucun calcul ne panique"))
    }

    /// Le relevé à enregistrer. Un banc interrompu garde ses trous ; à la main, une
    /// position pas encore prise n'y est pas.
    pub fn into_set(&self, window: &Window) -> Result<Set, String> {
        if !self.done.contains(&true) {
            return Err("rien n'a encore été mesuré".into());
        }
        let frequencies_hz = window.frequencies_hz();
        let kept: Vec<usize> =
            (0..self.done.len()).filter(|i| self.capture.mode == Mode::Bench || self.done[*i]).collect();
        let mut place = vec![usize::MAX; self.done.len()];
        kept.iter().enumerate().for_each(|(k, i)| place[*i] = k);
        let f = frequencies_hz.len();
        let spectrum = std::sync::Mutex::new(vec![[f32::NAN; 2]; kept.len() * f]);
        self.spectra(window, |i, s| {
            spectrum.lock().expect("aucun calcul ne panique")[place[i] * f..][..f].copy_from_slice(s);
        })?;
        let set = Set {
            frequencies_hz,
            mics: kept.iter().map(|i| self.capture.mics[*i]).collect(),
            has_phase: self.all(|t| t.timed)?,
            spectrum: spectrum.into_inner().expect("aucun calcul ne panique"),
        };
        set.check()?;
        Ok(set)
    }

    /// Vrai si toutes les prises faites remplissent la condition.
    pub fn all(&self, holds: impl Fn(&Impulse) -> bool) -> Result<bool, String> {
        let path = self.impulses();
        let mut file = File::open(&path).map_err(failed(&path))?;
        for i in (0..self.done.len()).filter(|i| self.done[*i]) {
            if !holds(&self.read(&mut file, i).map_err(failed(&path))?) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
