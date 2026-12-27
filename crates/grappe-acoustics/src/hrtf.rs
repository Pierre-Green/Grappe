//! Une tête mesurée : ce que devient, à chaque oreille, un son venu de n'importe quelle
//! direction. Le pavillon colore autrement l'avant, l'arrière et le haut : c'est ce qui
//! manque à une sphère.
//!
//! Mannequin Neumann KU100, base SADIE II de l'université de York : voir
//! `data/NOTICE.md`. `scripts/convertir-hrtf.py` fabrique le fichier et en décrit le format.
//!
//! **Niveau.** 0 dB en moyenne sur toutes les directions, pas de face : c'est ce que
//! suppose un casque égalisé en champ diffus.

use super::head;
use glam::DVec3;
use realfft::num_complex::Complex;
use realfft::RealFftPlanner;
use std::f64::consts::TAU;
use std::sync::OnceLock;

static KU100: &[u8] = include_bytes!("../data/ku100.hrtf");

/// Assez long pour lire entre deux raies en ligne droite.
const FFT: usize = 8192;

struct Ring {
    elevation_deg: f64,
    /// Réponses de l'oreille gauche, à azimuts réguliers, depuis l'avant et vers la gauche.
    responses: Vec<Vec<f32>>,
}

pub(crate) struct Hrtf {
    rate: f64,
    /// Instant de l'arrivée dans une réponse, échantillons.
    before: f64,
    radius_m: f64,
    rings: Vec<Ring>,
}

/// L'effet de la tête sur une oreille, pour une direction.
pub(crate) struct Ear {
    spectrum: Vec<Complex<f64>>,
    /// Écart entre deux raies, Hz.
    step_hz: f64,
    delay_s: f64,
}

/// La tête livrée, lue une seule fois.
pub(crate) fn ku100() -> &'static Hrtf {
    static READ: OnceLock<Hrtf> = OnceLock::new();
    READ.get_or_init(|| Hrtf::read(KU100).expect("fichier livré avec le logiciel, lu par les tests"))
}

impl Hrtf {
    fn read(bytes: &[u8]) -> Option<Self> {
        let mut rest = bytes.strip_prefix(b"GRAPHRTF")?;
        let mut word = || {
            let (head, tail) = rest.split_first_chunk::<4>()?;
            rest = tail;
            Some(*head)
        };
        let [rate, length, count] = [word()?, word()?, word()?].map(u32::from_le_bytes);
        let [unit, before, radius_m] = [word()?, word()?, word()?].map(f32::from_le_bytes);
        let sizes: Option<Vec<_>> =
            (0..count).map(|_| Some((f32::from_le_bytes(word()?), u32::from_le_bytes(word()?)))).collect();
        let mut responses = rest.chunks_exact(2 * length as usize).map(|r| {
            r.chunks_exact(2).map(|v| f32::from(i16::from_le_bytes([v[0], v[1]])) * unit).collect::<Vec<f32>>()
        });
        let rings = sizes?.into_iter().map(|(elevation, n)| {
            let responses: Vec<_> = responses.by_ref().take(n as usize).collect();
            (n > 0 && responses.len() == n as usize).then_some(Ring { elevation_deg: elevation.into(), responses })
        });
        let rings = rings.collect::<Option<Vec<_>>>()?;
        (rings.len() > 1).then_some(Self { rate: rate.into(), before: before.into(), radius_m: radius_m.into(), rings })
    }

    /// L'oreille gauche puis la droite, qui en est le miroir. `toward` : direction de la
    /// source, unitaire, `x` devant, `y` à gauche, `z` en haut.
    pub fn ears(&self, toward: DVec3, speed: f64) -> [Ear; 2] {
        let forward = RealFftPlanner::<f64>::new().plan_fft_forward(FFT);
        [toward, DVec3::new(toward.x, -toward.y, toward.z)].map(|toward| {
            let mut time = self.response(toward);
            time.resize(FFT, 0.0);
            let mut spectrum = forward.make_output_vec();
            forward.process(&mut time, &mut spectrum).expect("longueurs fixes");
            Ear {
                spectrum,
                step_hz: self.rate / FFT as f64,
                delay_s: head::path(toward.y) * self.radius_m / speed - self.before / self.rate,
            }
        })
    }

    /// Entre les deux anneaux voisins, et dans chacun entre les deux azimuts voisins.
    fn response(&self, toward: DVec3) -> Vec<f64> {
        let elevation = toward.z.clamp(-1.0, 1.0).asin().to_degrees();
        let turn = toward.y.atan2(toward.x).rem_euclid(TAU) / TAU;
        let above = self.rings.partition_point(|r| r.elevation_deg <= elevation).clamp(1, self.rings.len() - 1);
        let [low, high] = [&self.rings[above - 1], &self.rings[above]];
        let up = ((elevation - low.elevation_deg) / (high.elevation_deg - low.elevation_deg)).clamp(0.0, 1.0);
        let mut sum = vec![0.0; low.responses[0].len()];
        for (ring, share) in [(low, 1.0 - up), (high, up)] {
            let n = ring.responses.len();
            let at = turn * n as f64;
            let (first, beyond) = (at as usize, at.fract());
            for (i, share) in [(first, share * (1.0 - beyond)), (first + 1, share * beyond)] {
                sum.iter_mut().zip(&ring.responses[i % n]).for_each(|(s, v)| *s += share * f64::from(*v));
            }
        }
        sum
    }
}

impl Ear {
    pub fn gain(&self, f: f64) -> Complex<f64> {
        let at = f / self.step_hz;
        let k = (at as usize).min(self.spectrum.len() - 2);
        let between = (at - k as f64).min(1.0);
        let value = self.spectrum[k] * (1.0 - between) + self.spectrum[k + 1] * between;
        value * Complex::from_polar(1.0, -TAU * f * self.delay_s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_file_is_refused() {
        assert_eq!(Hrtf::read(KU100).unwrap().rings.len(), 24);
        assert!(Hrtf::read(&KU100[..KU100.len() - 1]).is_none());
        assert!(Hrtf::read(b"autre chose").is_none());
    }

    /// Moyennée sur toutes les directions, la tête ne colore rien.
    #[test]
    fn it_is_flat_on_average() {
        let head = ku100();
        let n = 1500;
        // Spirale de Fibonacci : des directions également réparties.
        let ears: Vec<Ear> = (0..n)
            .map(|i| {
                let z: f64 = 1.0 - (2.0 * i as f64 + 1.0) / n as f64;
                let (s, c) = (i as f64 * 2.399_963).sin_cos();
                let r = (1.0 - z * z).sqrt();
                head.ears(DVec3::new(r * c, r * s, z), 343.2).into_iter().next().unwrap()
            })
            .collect();
        for f in [60.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 12_000.0] {
            let mean = ears.iter().map(|e| e.gain(f).norm_sqr()).sum::<f64>() / n as f64;
            assert!((10.0 * mean.log10()).abs() < 0.7, "{f} Hz : {:.2} dB", 10.0 * mean.log10());
        }
    }
}
