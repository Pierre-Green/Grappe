//! Le fichier d'un relevé : des milliers de positions, une voie.
//!
//! ```text
//! 0   « SPKSET01 »
//! 8   u32 : longueur de l'en-tête
//! 12  en-tête JSON : forme et place de chaque bloc
//!     blocs de f32, petit-boutistes, alignés sur 64 octets
//! ```
//!
//! Deux rangements, parce qu'on lit de deux façons :
//! - `spectrum` va par **position** : une courbe complète est une seule lecture,
//!   et un banc de mesure écrit chaque position à sa place dès qu'elle est prise ;
//! - `bandLevels` va par **fréquence** : un ballon est une seule lecture, et
//!   l'ensemble tient en quelques mégaoctets quelle que soit la finesse des FFT.
//!
//! Une position prévue mais pas mesurée vaut NaN.
//!
//! Un projet embarque des relevés **réduits**, sans `spectrum` : les niveaux par
//! bande suffisent à la prédiction, pour quelques centièmes de la taille. Celui du grave
//! d'une enceinte à guide garde aussi sa phase par bande, `bandPhases`.

use super::response::{simplify, Band, Complex, Response};
use super::{AxisCurve, MeasurementSet, Mic};
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, SeekFrom, Write};

const MAGIC: &[u8; 8] = b"SPKSET01";
const ALIGN: usize = 64;
/// Finesse de `bandLevels`. Divisible par 12, 6 et 3.
pub const BANDS_PER_OCTAVE: usize = 24;
/// La phase par bande ne sert qu'au grave, et à son raccord.
const PHASE_BELOW_HZ: f64 = 2500.0;
/// Finesse d'une courbe dessinée.
const CURVE_PER_OCTAVE: f64 = 48.0;
/// À 20 °C, m/s.
pub const SPEED_OF_SOUND: f64 = 343.2;
const MAX_POSITIONS: usize = 1_000_000;
const MAX_FREQUENCIES: usize = 1_000_000;

/// Un relevé en mémoire.
pub struct Set {
    pub frequencies_hz: Vec<f32>,
    pub mics: Vec<Mic>,
    pub has_phase: bool,
    /// Position par position, `frequencies_hz.len()` valeurs chacune.
    pub spectrum: Vec<Complex>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Block {
    /// Octets depuis la fin de l'en-tête.
    offset: u64,
    shape: Vec<usize>,
}

impl Block {
    fn bytes(&self) -> Option<u64> {
        self.shape.iter().try_fold(4u64, |n, d| n.checked_mul(*d as u64))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Header {
    has_phase: bool,
    bands_per_octave: usize,
    /// [F] Hz, croissantes.
    frequencies: Block,
    /// [N, 3] plateau, roulis (degrés), distance (m).
    positions: Block,
    /// [N, F, 2] parties réelle et imaginaire ; 0 dB vaut 1.
    /// Absent d'un relevé réduit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    spectrum: Option<Block>,
    /// [B] Hz.
    band_frequencies: Block,
    /// [B, N] dB.
    band_levels: Block,
    /// [B, N] degrés, trajet retiré ; NaN au-dessus de `PHASE_BELOW_HZ`. Seulement dans un
    /// relevé réduit de grave.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    band_phases: Option<Block>,
}

fn put(w: &mut impl Write, values: impl Iterator<Item = f32>) -> std::io::Result<()> {
    let mut buffer = Vec::with_capacity(1 << 16);
    for v in values {
        buffer.extend_from_slice(&v.to_le_bytes());
        if buffer.len() >= 1 << 16 {
            w.write_all(&buffer)?;
            buffer.clear();
        }
    }
    // Les blocs commencent sur 64 octets ; tous ont un nombre entier de f32.
    w.write_all(&buffer)
}

fn put_header(w: &mut impl Write, header: &Header) -> std::io::Result<()> {
    let mut json = serde_json::to_vec(header)?;
    json.resize((12 + json.len()).next_multiple_of(ALIGN) - 12, b' ');
    w.write_all(MAGIC)?;
    w.write_all(&(json.len() as u32).to_le_bytes())?;
    w.write_all(&json)
}

/// Un bloc et de quoi aligner le suivant.
fn put_block(w: &mut impl Write, count: usize, values: &mut dyn Iterator<Item = f32>) -> std::io::Result<()> {
    put(w, values)?;
    w.write_all(&vec![0; (count * 4).next_multiple_of(ALIGN) - count * 4])
}

/// Niveaux par bande, fréquence par fréquence.
#[derive(Clone, Debug)]
pub struct Levels {
    pub frequencies_hz: Vec<f32>,
    pub positions: usize,
    pub db: Vec<f32>,
    /// Degrés, trajet de l'origine au micro retiré. `None` : pas demandée, ou pas mesurée.
    pub phases_deg: Option<Vec<f32>>,
}

/// Les bandes d'un relevé, prêtes à lire un spectre.
pub struct Meter {
    bands: Vec<(f64, Band)>,
}

impl Meter {
    pub fn new(hz: &[f32]) -> Self {
        let (first, last) = (f64::from(hz[0]), f64::from(hz[hz.len() - 1]));
        let per = BANDS_PER_OCTAVE as f64;
        let k = |f: f64| (f / 1000.0).log2() * per;
        let bands = ((k(first) - 1e-6).ceil() as i64..=(k(last) + 1e-6).floor() as i64)
            .map(|k| 1000.0 * 2f64.powf(k as f64 / per))
            .filter_map(|f| Some((f, Band::new(hz, f, per)?)))
            .collect();
        Self { bands }
    }
}

impl Levels {
    /// Rien de mesuré encore : des NaN partout.
    pub fn empty(meter: &Meter, positions: usize) -> Self {
        Self {
            frequencies_hz: meter.bands.iter().map(|b| b.0 as f32).collect(),
            positions,
            db: vec![f32::NAN; meter.bands.len() * positions],
            phases_deg: None,
        }
    }

    pub fn put(&mut self, meter: &Meter, position: usize, spectrum: &[Complex]) {
        for (b, (_, band)) in meter.bands.iter().enumerate() {
            self.db[b * self.positions + position] = band.level_db(spectrum) as f32;
        }
    }

    fn compute(set: &Set) -> Self {
        let meter = Meter::new(&set.frequencies_hz);
        let mut levels = Self::empty(&meter, set.mics.len());
        for (p, spectrum) in set.spectrum.chunks_exact(set.frequencies_hz.len()).enumerate() {
            levels.put(&meter, p, spectrum);
        }
        levels
    }

    pub fn band(&self, b: usize) -> &[f32] {
        &self.db[b * self.positions..(b + 1) * self.positions]
    }

    /// Regroupe en bandes plus larges, en énergie : 12, 6 ou 3 par octave.
    pub fn simplified(&self, per_octave: usize) -> Result<Self, String> {
        if per_octave == BANDS_PER_OCTAVE {
            return Ok(self.clone());
        }
        if ![3, 6, 12].contains(&per_octave) {
            return Err(format!("bandes par octave : 24, 12, 6 ou 3, pas {per_octave}"));
        }
        let group = (BANDS_PER_OCTAVE / per_octave) as i64;
        let count = self.frequencies_hz.len() as i64;
        let first = (f64::from(self.frequencies_hz[0]) / 1000.0).log2() * BANDS_PER_OCTAVE as f64;
        // Bandes centrées sur 1 kHz, comme les tiers d'octave usuels.
        let start = (-first.round() as i64).rem_euclid(group);
        let mut out = Self { frequencies_hz: vec![], positions: self.positions, db: vec![], phases_deg: None };
        let mut sum = vec![0f32; self.positions];
        for centre in (start..count).step_by(group as usize) {
            sum.fill(0.0);
            let mut total = 0.0;
            for b in (centre - group / 2).max(0)..=(centre + group / 2).min(count - 1) {
                // Les bandes du bord sont à cheval sur deux groupes.
                let weight = if (b - centre).abs() == group / 2 { 0.5 } else { 1.0 };
                total += weight;
                for (s, db) in sum.iter_mut().zip(self.band(b as usize)) {
                    *s += weight * 10f32.powf(db / 10.0);
                }
            }
            out.frequencies_hz.push(self.frequencies_hz[centre as usize]);
            out.db.extend(sum.iter().map(|s| 10.0 * (s / total).log10()));
        }
        Ok(out)
    }

    /// Pour l'interface : nombre de bandes (u32), leurs fréquences, puis les
    /// niveaux, le tout petit-boutiste.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = (self.frequencies_hz.len() as u32).to_le_bytes().to_vec();
        out.extend(self.frequencies_hz.iter().chain(&self.db).flat_map(|v| v.to_le_bytes()));
        out
    }
}

impl Set {
    pub fn check(&self) -> Result<(), String> {
        let hz = &self.frequencies_hz;
        if hz.len() < 2 || hz[0] <= 0.0 || !hz.windows(2).all(|w| w[0] < w[1]) || !hz[hz.len() - 1].is_finite() {
            return Err("il faut au moins deux fréquences, positives et croissantes".into());
        }
        if self.mics.is_empty() || self.mics.len() > MAX_POSITIONS || !self.mics.iter().all(Mic::check) {
            return Err("positions de micro absentes ou hors domaine".into());
        }
        if self.spectrum.len() != self.mics.len() * hz.len() {
            return Err("il manque des valeurs".into());
        }
        Ok(())
    }

    pub fn write(&self, w: &mut impl Write) -> Result<(), String> {
        self.check()?;
        let levels = Levels::compute(self);
        let (n, f, b) = (self.mics.len(), self.frequencies_hz.len(), levels.frequencies_hz.len());
        if b == 0 {
            return Err("bande de fréquences trop étroite".into());
        }
        let mut end = 0u64;
        let mut block = |shape: Vec<usize>| {
            let block = Block { offset: end, shape };
            end = (end + block.bytes().expect("tient en mémoire")).next_multiple_of(ALIGN as u64);
            block
        };
        let header = Header {
            has_phase: self.has_phase,
            bands_per_octave: BANDS_PER_OCTAVE,
            frequencies: block(vec![f]),
            positions: block(vec![n, 3]),
            band_frequencies: block(vec![b]),
            band_levels: block(vec![b, n]),
            band_phases: None,
            spectrum: Some(block(vec![n, f, 2])),
        };
        let mut run = || -> std::io::Result<()> {
            put_header(w, &header)?;
            let mut place = |count, values: &mut dyn Iterator<Item = f32>| put_block(w, count, values);
            place(f, &mut self.frequencies_hz.iter().copied())?;
            let positions = self.mics.iter().flat_map(|m| [m.plateau_deg, m.roll_deg, m.distance_m]);
            place(3 * n, &mut positions.map(|v| v as f32))?;
            place(b, &mut levels.frequencies_hz.iter().copied())?;
            place(b * n, &mut levels.db.iter().copied())?;
            place(2 * n * f, &mut self.spectrum.iter().flatten().copied())
        };
        run().map_err(|e| e.to_string())
    }
}

/// Un relevé sur disque, lu morceau par morceau.
pub struct Reader<R> {
    source: R,
    header: Header,
    data_start: u64,
}

impl<R: Read + Seek> Reader<R> {
    pub fn open(mut source: R) -> Result<Self, String> {
        let broken = |_| "relevé illisible ou tronqué".to_string();
        let mut start = [0u8; 12];
        source.read_exact(&mut start).map_err(broken)?;
        if &start[..8] != MAGIC {
            return Err("ce fichier n'est pas un relevé, ou d'une version plus récente".into());
        }
        let length = u32::from_le_bytes([start[8], start[9], start[10], start[11]]);
        if length > 1 << 20 {
            return Err("relevé : en-tête invalide".into());
        }
        let mut json = vec![0; length as usize];
        source.read_exact(&mut json).map_err(broken)?;
        let header: Header = serde_json::from_slice(&json).map_err(|e| format!("relevé : en-tête invalide ({e})"))?;
        let size = source.seek(SeekFrom::End(0)).map_err(broken)?;
        let data_start = 12 + u64::from(length);

        // Tout est vérifié ici : une lecture ne peut plus sortir du fichier.
        let h = &header;
        let (f, n, b) = match (&h.frequencies.shape[..], &h.positions.shape[..], &h.band_frequencies.shape[..]) {
            ([f], [n, 3], [b]) => (*f, *n, *b),
            _ => return Err("relevé : blocs de forme inattendue".into()),
        };
        let shapes = h.spectrum.as_ref().is_none_or(|s| s.shape == [n, f, 2])
            && h.band_levels.shape == [b, n]
            && h.band_phases.as_ref().is_none_or(|p| p.shape == [b, n])
            && h.bands_per_octave == BANDS_PER_OCTAVE
            && (2..=MAX_FREQUENCIES).contains(&f)
            && (1..=MAX_POSITIONS).contains(&n)
            && (1..=10_000).contains(&b);
        let fits = [&h.frequencies, &h.positions, &h.band_frequencies, &h.band_levels].into_iter().chain(&h.spectrum).chain(&h.band_phases).all(|b| {
            let end = b.bytes().and_then(|s| s.checked_add(b.offset)?.checked_add(data_start));
            end.is_some_and(|end| end <= size)
        });
        if !shapes || !fits {
            return Err("relevé incomplet ou blocs incohérents".into());
        }
        Ok(Self { source, header, data_start })
    }

    pub fn has_phase(&self) -> bool {
        self.header.has_phase
    }

    fn read(&mut self, block_offset: u64, skip: u64, count: usize) -> Result<Vec<f32>, String> {
        let mut bytes = vec![0; count * 4];
        self.source
            .seek(SeekFrom::Start(self.data_start + block_offset + skip * 4))
            .and_then(|_| self.source.read_exact(&mut bytes))
            .map_err(|e| format!("lecture du relevé : {e}"))?;
        Ok(bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect())
    }

    fn whole(&mut self, pick: impl Fn(&Header) -> &Block) -> Result<Vec<f32>, String> {
        let block = pick(&self.header).clone();
        self.read(block.offset, 0, block.shape.iter().product())
    }

    pub fn mics(&mut self) -> Result<Vec<Mic>, String> {
        let raw = self.whole(|h| &h.positions)?;
        let mics: Vec<Mic> = raw
            .chunks_exact(3)
            .map(|p| Mic { plateau_deg: p[0].into(), roll_deg: p[1].into(), distance_m: p[2].into() })
            .collect();
        if !mics.iter().all(Mic::check) {
            return Err("relevé : positions hors domaine".into());
        }
        Ok(mics)
    }

    pub fn levels(&mut self) -> Result<Levels, String> {
        Ok(Levels {
            frequencies_hz: self.whole(|h| &h.band_frequencies)?,
            positions: self.header.positions.shape[0],
            db: self.whole(|h| &h.band_levels)?,
            phases_deg: None,
        })
    }

    /// Ce que le ballon lit de ce relevé : positions, niveaux, et la phase s'il s'agit du grave.
    pub fn for_balloon(&mut self, set: &MeasurementSet) -> Result<(Vec<Mic>, Levels), String> {
        let mut levels = self.levels()?;
        if set.is_low() {
            levels.phases_deg = self.phases()?;
        }
        Ok((self.mics()?, levels))
    }

    /// Phase par bande, rangée comme les niveaux. `None` : le relevé ne l'a pas.
    fn phases(&mut self) -> Result<Option<Vec<f32>>, String> {
        if let Some(kept) = self.header.band_phases.clone() {
            return self.read(kept.offset, 0, kept.shape.iter().product()).map(Some);
        }
        let Some(spectrum) = self.header.spectrum.clone().filter(|_| self.has_phase()) else { return Ok(None) };
        let (hz, mics) = (self.whole(|h| &h.frequencies)?, self.mics()?);
        let meter = Meter::new(&hz);
        // Rien au-dessus ne sert : le début de chaque courbe suffit.
        let edge = PHASE_BELOW_HZ * 2f64.powf(1.0 / BANDS_PER_OCTAVE as f64);
        let read = (hz.partition_point(|f| f64::from(*f) <= edge) + 1).min(hz.len());
        let used = meter.bands.iter().take_while(|b| b.0 <= PHASE_BELOW_HZ).count();
        let mut out = vec![f32::NAN; self.header.band_levels.shape.iter().product()];
        for (p, mic) in mics.iter().enumerate() {
            let raw = self.read(spectrum.offset, (p * hz.len() * 2) as u64, read * 2)?;
            let delay_s = mic.distance_m / SPEED_OF_SOUND;
            let still: Vec<Complex> = raw.chunks_exact(2).zip(&hz).map(|(z, f)| {
                let (s, c) = (std::f64::consts::TAU * f64::from(*f) * delay_s).sin_cos();
                let (re, im) = (f64::from(z[0]), f64::from(z[1]));
                [(re * c - im * s) as f32, (re * s + im * c) as f32]
            }).collect();
            for (b, (_, band)) in meter.bands[..used].iter().enumerate() {
                out[b * mics.len() + p] = band.phase_deg(&still) as f32;
            }
        }
        Ok(Some(out))
    }

    /// Le même relevé sans ses courbes complètes, celui qu'un projet embarque. Le
    /// même relevé donne toujours les mêmes octets. `with_phase` : pour le grave.
    pub fn reduced(&mut self, with_phase: bool) -> Result<Vec<u8>, String> {
        let h = self.header.clone();
        let phases = if with_phase { self.phases()? } else { None };
        let mut end = 0u64;
        let mut values = Vec::new();
        let mut take = |block: &Block, read: &mut Self| -> Result<Block, String> {
            let count: usize = block.shape.iter().product();
            values.push(read.read(block.offset, 0, count)?);
            let moved = Block { offset: end, shape: block.shape.clone() };
            end = (end + 4 * count as u64).next_multiple_of(ALIGN as u64);
            Ok(moved)
        };
        let header = Header {
            has_phase: h.has_phase,
            bands_per_octave: h.bands_per_octave,
            frequencies: take(&h.frequencies, self)?,
            positions: take(&h.positions, self)?,
            band_frequencies: take(&h.band_frequencies, self)?,
            band_levels: take(&h.band_levels, self)?,
            band_phases: phases.as_ref().map(|_| Block { offset: end, shape: h.band_levels.shape.clone() }),
            spectrum: None,
        };
        values.extend(phases);
        let mut out = Vec::new();
        let run = put_header(&mut out, &header)
            .and_then(|()| values.iter().try_for_each(|v| put_block(&mut out, v.len(), &mut v.iter().copied())));
        run.map_err(|e| e.to_string())?;
        Ok(out)
    }

    /// La réponse dans l'axe. `None` : pas de position dans l'axe, ou pas encore prise.
    pub fn axis(&mut self) -> Result<Option<AxisCurve>, String> {
        let mics = self.mics()?;
        for (i, mic) in mics.iter().enumerate().filter(|(_, m)| m.plateau_deg < 1e-3) {
            if let Some(response) = self.response(i, true)? {
                return Ok(Some(AxisCurve::new(response, mic.distance_m)));
            }
        }
        Ok(None)
    }

    /// La courbe d'une position, simplifiée pour l'affichage. `None` : pas mesurée.
    /// `remove_delay` retire de la phase le trajet de l'origine au micro.
    pub fn response(&mut self, position: usize, remove_delay: bool) -> Result<Option<Response>, String> {
        let Some(spectrum) = self.header.spectrum.clone() else {
            return Err("ce relevé réduit n'a plus ses courbes complètes".into());
        };
        let [n, f, _] = spectrum.shape[..] else { unreachable!("vérifié à l'ouverture") };
        if position >= n {
            return Err("cette position n'est pas dans le relevé".into());
        }
        let hz = self.whole(|h| &h.frequencies)?;
        let raw = self.read(spectrum.offset, (position * f * 2) as u64, f * 2)?;
        if raw[0].is_nan() {
            return Ok(None);
        }
        let delay_s = if remove_delay { self.mics()?[position].distance_m / SPEED_OF_SOUND } else { 0.0 };
        let spectrum: Vec<Complex> = raw.chunks_exact(2).map(|z| [z[0], z[1]]).collect();
        Ok(Some(simplify(&hz, &spectrum, self.has_phase(), CURVE_PER_OCTAVE, delay_s)))
    }
}
