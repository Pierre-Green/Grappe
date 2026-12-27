//! Le moteur : le morceau, la place, les réglages, et des fondus partout où l'un change.
//!
//! Le passé du morceau est gardé en fréquence, commun à toutes les places. Une nouvelle
//! place sonne donc juste dès son premier échantillon.

use crate::limiter::Limiter;
use crate::reader::{Reader, Track};
use crate::room::{Room, Spectrum};
use crate::{from_db, Frame, BLOCK};
use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::collections::VecDeque;
use std::sync::Arc;

/// Fondu d'une place à l'autre, s.
const FADE_S: f64 = 0.06;
/// Départ, arrêt et changement de morceau, s : une coupure nette claque.
const SOFT_S: f64 = 0.02;
/// Constante de temps des réglages de niveau, s.
const GLIDE_S: f64 = 0.015;
const MEMORY_S: f64 = 3.0;
/// Ce qu'une place peut ajouter au morceau, dB : collé à une enceinte, le niveau réel
/// serait démesuré, et une place muette demanderait un gain sans fin à niveau égal.
const MOST_DB: f64 = 12.0;
/// Marge avant le limiteur, dB : à niveau égal, une tête mesurée fait des crêtes jusqu'à 3 dB
/// plus hautes. Le son d'origine baisse d'autant, pour rester comparable.
pub const HEADROOM_DB: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mix {
    pub playing: bool,
    /// Le morceau tel quel, sans la salle.
    pub original: bool,
    /// Toutes les places au même niveau, pour comparer les timbres.
    pub leveled: bool,
    pub volume_db: f64,
}

/// Une valeur qui va en ligne droite vers sa cible, 0 ou 1.
struct Fade {
    value: f32,
    up: bool,
    step: f32,
}

impl Fade {
    fn new(seconds: f64, rate: f64) -> Self {
        Self { value: 0.0, up: true, step: (1.0 / (seconds * rate)) as f32 }
    }
    fn next(&mut self) -> f32 {
        let step = if self.up { self.step } else { -self.step };
        self.value = (self.value + step).clamp(0.0, 1.0);
        self.value
    }
    fn is_over(&self) -> bool {
        !self.up && self.value == 0.0
    }
}

struct Song {
    reader: Reader,
    fade: Fade,
}

struct Voice {
    room: Arc<Room>,
    fade: Fade,
    /// Son niveau à elle : celui de la suivante ne touche pas une place qui joue encore.
    trim: f32,
}

pub struct Engine {
    rate: f64,
    mix: Mix,
    songs: Vec<Song>,
    voices: Vec<Voice>,
    room: Option<Arc<Room>>,
    dry: Arc<Room>,
    /// Dernier bloc de chaque canal, puis le bloc courant.
    recent: Vec<Vec<f32>>,
    /// Spectres passés, du plus récent au plus ancien, un par canal.
    past: VecDeque<Vec<Spectrum>>,
    volume: f32,
    flow: Fade,
    limiter: Limiter,
    forward: Arc<dyn RealToComplex<f32>>,
    inverse: Arc<dyn ComplexToReal<f32>>,
}

impl Engine {
    /// `lead_s` : le silence que chaque place garde avant la première arrivée.
    pub fn new(sample_rate_hz: u32, lead_s: f64) -> Self {
        let rate = f64::from(sample_rate_hz);
        let dry = Arc::new(Room::dry((lead_s * rate).round() as usize));
        let mut planner = RealFftPlanner::new();
        Self {
            rate,
            mix: Mix { playing: false, original: false, leveled: false, volume_db: -60.0 },
            songs: Vec::new(),
            voices: Vec::new(),
            room: None,
            recent: vec![vec![0.0; 2 * BLOCK]; dry.parts.len()],
            past: VecDeque::new(),
            dry,
            // Muet jusqu'au premier réglage : jamais un départ à plein volume.
            volume: 0.0,
            flow: Fade::new(SOFT_S, rate),
            limiter: Limiter::new(sample_rate_hz),
            forward: planner.plan_fft_forward(2 * BLOCK),
            inverse: planner.plan_fft_inverse(2 * BLOCK),
        }
    }

    /// Prend la suite de l'ancien morceau, en fondu.
    pub fn set_track(&mut self, track: Option<Arc<Track>>) {
        self.start(track.and_then(|t| Reader::new(t, self.rate as u32)));
    }

    /// Reprend le morceau à cet instant, en fondu. En pause, il y restera.
    pub fn seek(&mut self, seconds: f64) {
        if let Some(song) = self.songs.iter().find(|s| s.fade.up) {
            self.start(Some(song.reader.moved_to(seconds)));
        }
    }

    /// Où en est le morceau, s.
    pub fn position_s(&self) -> f64 {
        self.songs.iter().find(|s| s.fade.up).map_or(0.0, |s| s.reader.position_s())
    }

    fn start(&mut self, reader: Option<Reader>) {
        if self.is_still() {
            // Rien ne s'entend : pas de fondu, ni de reste de l'ancien passage à la reprise.
            self.songs.clear();
            self.past.clear();
            self.recent.iter_mut().for_each(|r| r.fill(0.0));
        }
        self.songs.iter_mut().for_each(|s| s.fade.up = false);
        self.songs.extend(reader.map(|reader| Song { reader, fade: Fade::new(SOFT_S, self.rate) }));
    }

    /// Passe à une autre place sans couper le morceau.
    pub fn set_room(&mut self, room: Option<Arc<Room>>) {
        self.room = room;
        self.follow();
    }

    pub fn set_mix(&mut self, mix: Mix) {
        self.mix = mix;
        self.follow();
    }

    /// Le limiteur baisse le son en ce moment.
    pub fn is_limiting(&self) -> bool {
        self.limiter.is_working() && !self.is_still()
    }

    /// En pause, fondu fini : le morceau n'avance plus.
    pub fn is_still(&self) -> bool {
        !self.mix.playing && self.flow.value == 0.0
    }

    /// Une seule voix monte : celle qu'on doit entendre.
    fn follow(&mut self) {
        let wanted = if self.mix.original { Some(self.dry.clone()) } else { self.room.clone() };
        for v in &mut self.voices {
            v.fade.up = wanted.as_ref().is_some_and(|w| Arc::ptr_eq(w, &v.room));
        }
        if let Some(room) = wanted.filter(|_| !self.voices.iter().any(|v| v.fade.up)) {
            let trim = self.trim(&room);
            self.voices.push(Voice { room, fade: Fade::new(FADE_S, self.rate), trim });
        }
    }

    fn trim(&self, room: &Room) -> f32 {
        let place = if self.mix.leveled { (-room.relative_db).min(MOST_DB) } else { (MOST_DB - room.relative_db).min(0.0) };
        from_db(place - HEADROOM_DB)
    }

    pub fn render(&mut self, out: &mut [Frame; BLOCK]) {
        out.fill([0.0; 2]);
        if self.is_still() {
            return;
        }
        self.read_song();
        let glide = (1.0 - (-1.0 / (GLIDE_S * self.rate)).exp()) as f32;

        let mut voices = std::mem::take(&mut self.voices);
        for voice in &mut voices {
            let ears = [0, 1].map(|ear| self.convolve(&voice.room, ear));
            let target = if voice.fade.up { self.trim(&voice.room) } else { voice.trim };
            for (i, frame) in out.iter_mut().enumerate() {
                voice.trim += (target - voice.trim) * glide;
                let gain = voice.trim * voice.fade.next();
                frame[0] += gain * ears[0][BLOCK + i];
                frame[1] += gain * ears[1][BLOCK + i];
            }
        }
        voices.retain(|v| !v.fade.is_over());
        self.voices = voices;

        let volume = from_db(self.mix.volume_db);
        self.flow.up = self.mix.playing;
        for frame in out {
            self.volume += (volume - self.volume) * glide;
            let limited = self.limiter.next(frame.map(|v| v * self.volume));
            let flow = self.flow.next();
            *frame = limited.map(|v| v * flow);
        }
    }

    /// Blocs gardés : la plus longue des réponses fait 2^17 échantillons à 44,1 kHz.
    fn memory(&self) -> usize {
        (MEMORY_S * self.rate) as usize / BLOCK + 1
    }

    /// Un bloc du morceau, et son spectre au début de `past`.
    fn read_song(&mut self) {
        let mut fresh = vec![vec![0.0; BLOCK]; self.recent.len()];
        for song in &mut self.songs {
            let gains: [f32; BLOCK] = std::array::from_fn(|_| song.fade.next());
            song.reader.add_to(&mut fresh, &gains);
        }
        self.songs.retain(|s| !s.fade.is_over());
        let mut spectra = Vec::with_capacity(fresh.len());
        for (recent, fresh) in self.recent.iter_mut().zip(&fresh) {
            recent.copy_within(BLOCK.., 0);
            recent[BLOCK..].copy_from_slice(fresh);
            // Un échantillon impossible empoisonnerait tout le bloc.
            recent[BLOCK..].iter_mut().filter(|v| !v.is_finite()).for_each(|v| *v = 0.0);
            let mut spectrum = self.forward.make_output_vec();
            self.forward.process(&mut recent.clone(), &mut spectrum).expect("longueurs fixes");
            spectra.push(spectrum);
        }
        self.past.push_front(spectra);
        self.past.truncate(self.memory());
    }

    /// Ce qu'entend une oreille : la seconde moitié du résultat est le bloc courant.
    fn convolve(&self, room: &Room, ear: usize) -> Vec<f32> {
        debug_assert!(room.blocks() <= self.memory());
        let mut sum = vec![Complex::new(0.0f32, 0.0); BLOCK + 1];
        for (channel, ears) in room.parts.iter().enumerate() {
            for (part, spectra) in ears[ear].iter().zip(&self.past) {
                let (Some(part), Some(x)) = (part, spectra.get(channel)) else { continue };
                sum.iter_mut().zip(part).zip(x).for_each(|((s, h), x)| *s += h * x);
            }
        }
        // Réels par nature : l'arrondi leur laisse une trace que l'inverse refuse.
        sum[0].im = 0.0;
        sum[BLOCK].im = 0.0;
        let mut time = self.inverse.make_output_vec();
        self.inverse.process(&mut sum, &mut time).expect("longueurs fixes");
        time
    }
}
