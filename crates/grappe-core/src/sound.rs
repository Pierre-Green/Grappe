//! Les morceaux qu'on écoute dans la salle : WAV, AIFF, FLAC ou MP3, gardés tels quels.
//!
//! Un son est désigné par l'empreinte de son fichier : le même, importé deux fois ou reçu
//! avec un projet, n'existe qu'une fois.

use crate::equipment::{fingerprint, is_fingerprint};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::TrackType;
use symphonia::core::io::MediaSourceStream;

pub const EXTENSIONS: [&str; 5] = ["wav", "aif", "aiff", "flac", "mp3"];
/// Chaque projet emporte ses sons : un enregistrement entier l'alourdirait trop.
pub const MAX_BYTES: u64 = 200 << 20;
const MAX_DURATION_S: usize = 20 * 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sound {
    /// Empreinte SHA-256 du fichier.
    pub id: String,
    pub name: String,
    /// Extension d'origine, en minuscules.
    pub format: String,
    pub duration_s: f64,
    pub channels: usize,
    pub sample_rate_hz: u32,
    pub size_bytes: u64,
}

/// Un son décodé : une voie, ou L et R. Au-delà de deux voies, leur moyenne.
pub struct Decoded {
    pub sample_rate_hz: u32,
    pub channels: usize,
    pub tracks: Vec<Vec<f32>>,
}

impl Decoded {
    pub fn frames(&self) -> usize {
        self.tracks.first().map_or(0, Vec::len)
    }
}

impl Sound {
    /// Décode le fichier en entier : ce qui entre dans la bibliothèque s'écoute.
    pub fn read(name: &str, extension: &str, bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() as u64 > MAX_BYTES {
            return Err(format!("fichier trop lourd, {} Mo au plus", MAX_BYTES >> 20));
        }
        let decoded = decode(bytes.to_vec())?;
        Ok(Self {
            id: fingerprint(bytes),
            name: name.into(),
            format: extension.to_lowercase(),
            duration_s: decoded.frames() as f64 / f64::from(decoded.sample_rate_hz),
            channels: decoded.channels,
            sample_rate_hz: decoded.sample_rate_hz,
            size_bytes: bytes.len() as u64,
        })
    }

    pub fn check(&self) -> Result<(), String> {
        if !is_fingerprint(&self.id) {
            return Err(format!("empreinte invalide : « {} »", self.id));
        }
        if self.name.trim().is_empty() {
            return Err("un son doit avoir un nom".into());
        }
        Ok(())
    }
}

pub fn decode(bytes: Vec<u8>) -> Result<Decoded, String> {
    let unreadable = |e: Error| format!("ce fichier ne se lit pas comme un WAV, un AIFF, un FLAC ou un MP3 ({e})");
    let source = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let probe = symphonia::default::get_probe();
    let mut format = probe.probe(&Hint::new(), source, Default::default(), Default::default()).map_err(unreadable)?;
    let track = format.default_track(TrackType::Audio).ok_or("ce fichier ne contient pas de son")?;
    let id = track.id;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("ce fichier ne contient pas de son")?;
    let options = AudioDecoderOptions::default();
    let mut decoder = symphonia::default::get_codecs().make_audio_decoder(params, &options).map_err(unreadable)?;

    let mut out = Decoded { sample_rate_hz: 0, channels: 0, tracks: Vec::new() };
    let mut block: Vec<f32> = Vec::new();
    // Un fichier coupé net garde ce qui précède la coupure.
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != id {
            continue;
        }
        let audio = match decoder.decode(&packet) {
            Ok(audio) => audio,
            // Un bloc abîmé ne condamne pas le morceau.
            Err(Error::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let (rate, channels) = (audio.spec().rate(), audio.spec().channels().count());
        if out.channels == 0 {
            (out.sample_rate_hz, out.channels) = (rate, channels);
            out.tracks = vec![Vec::new(); if channels == 2 { 2 } else { 1 }];
        }
        if channels == 0 || (rate, channels) != (out.sample_rate_hz, out.channels) {
            return Err("ce fichier change de format en cours de route".into());
        }
        block.resize(audio.samples_interleaved(), 0.0);
        audio.copy_to_slice_interleaved(&mut block);
        if let [left, right] = &mut out.tracks[..] {
            left.extend(block.iter().step_by(2));
            right.extend(block.iter().skip(1).step_by(2));
        } else {
            out.tracks[0].extend(block.chunks_exact(channels).map(|frame| frame.iter().sum::<f32>() / channels as f32));
        }
        if out.frames() > MAX_DURATION_S * rate as usize {
            return Err(format!("morceau trop long, {} minutes au plus", MAX_DURATION_S / 60));
        }
    }
    if out.frames() == 0 {
        return Err("ce fichier ne contient aucun son lisible".into());
    }
    if !(8_000..=192_000).contains(&out.sample_rate_hz) {
        return Err(format!("fréquence d'échantillonnage non prise en charge : {} Hz", out.sample_rate_hz));
    }
    Ok(out)
}
