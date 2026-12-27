//! Le rayonnement d'une enceinte d'après ses ballons, dans la convention des cartes : une
//! pression relative, 1 dans l'axe à 1 m.
//!
//! Les cartes supposent chaque enceinte réglée à plat dans l'axe. Le ballon est donc ramené
//! à son niveau dans l'axe, fréquence par fréquence, comme le sont les relevés de `measured`.
//! Sa phase, elle, reste celle du relevé.
//!
//! Un ballon fabriqué par `generate` est déjà dans cette convention : il est lu tel quel.
//!
//! Là où il ne dit rien, `pressure` rend `None` : l'appelant passe au ballon suivant.

use super::balloon::at_frequency;
use super::{Complex, Loudspeaker, Source};
use glam::DVec3;
use grain_format::Grain;
use std::io::{Read, Seek};
use std::sync::Arc;

/// Finesse de la table, par octave. Le calcul interpole entre deux lignes.
const PER_OCTAVE: i32 = 24;
/// De 19,7 Hz à 20,2 kHz autour de 1 kHz.
const LINES: std::ops::RangeInclusive<i32> = -136..=104;
/// Un creux dans l'axe, entre deux voies sans filtre, ne doit pas faire exploser le reste :
/// l'axe compte au moins pour ça de la somme des voies.
const SHALLOWEST: f64 = 0.1;
/// Évite la singularité 1/r.
const MIN_DISTANCE_M: f64 = 0.1;

/// Partagé : douze boîtes identiques n'en gardent qu'un.
#[derive(Clone, Debug)]
pub struct Directivity {
    speaker: Arc<Loudspeaker>,
    frequencies: Vec<f64>,
    /// Par fréquence, ce que chaque source reçoit, l'axe ramené à 1. `None` : une donnée
    /// manque, ou rien ne joue.
    drives: Vec<Option<Vec<Complex>>>,
    /// Fabriqué par `generate` : niveau et bande sont ceux des cartes, rien n'est ramené.
    generated: bool,
    notes: Vec<String>,
}

impl Directivity {
    /// `variant` : obligatoire si le fichier en a.
    pub fn load<R: Read + Seek>(grain: &mut Grain<R>, variant: Option<&str>) -> Result<Self, String> {
        let frequencies: Vec<f64> = LINES.map(|k| 1000.0 * 2f64.powf(f64::from(k) / f64::from(PER_OCTAVE))).collect();
        let speaker = Loudspeaker::load(grain, variant, &frequencies)?;
        let made = grain.element()["acoustic"][super::generate::MARK].clone();
        let generated = made["level"] == super::generate::LEVEL;
        let axis = DVec3::X;
        let toward: Vec<_> = speaker.sources.iter().map(|s| s.balloon.stencil(s.orientation.inverse() * axis)).collect();
        if toward.iter().any(|t| t.is_empty()) {
            return Err(format!("{} : le ballon n'est pas mesuré dans l'axe", speaker.id));
        }
        let speed = super::Atmosphere::default().speed_of_sound();
        let drive = |(i, f): (usize, &f64)| -> Option<Vec<Complex>> {
            let k = std::f64::consts::TAU * f / speed;
            let mut out = Vec::new();
            let (mut sum, mut energy) = (Complex::ZERO, 0.0);
            for (s, toward) in speaker.sources.iter().zip(&toward) {
                if !s.plays(*f) {
                    out.push(Complex::ZERO);
                    continue;
                }
                let volts = s.passive[i].filter(|_| s.balloon.covered[i])? * s.polarity;
                // De très loin, dans l'axe, depuis l'origine de l'élément.
                let p = volts * s.balloon.at(toward, i) * Complex::from_polar(1.0, k * axis.dot(s.position));
                sum += p;
                energy += p.norm_sqr();
                out.push(volts);
            }
            let level = sum.norm().max(SHALLOWEST * energy.sqrt());
            let level = if generated && level > 0.0 { 1.0 } else { level };
            (level > 0.0).then(|| out.into_iter().map(|v| v / level).collect())
        };
        let drives: Vec<_> = frequencies.iter().enumerate().map(drive).collect();
        if drives.windows(2).all(|w| w[0].is_none() || w[1].is_none()) {
            return Err(format!("{} : aucune fréquence utilisable", speaker.id));
        }
        // Un fichier que l'application a écrit dit lui-même ce qu'il suppose.
        let own: Vec<String> = made["notes"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect();
        let notes = if own.is_empty() && !generated { Self::suppositions(&speaker) } else { own };
        Ok(Self { speaker: Arc::new(speaker), frequencies, drives, generated, notes })
    }

    /// Variantes entre lesquelles choisir ; vide : l'élément n'en a pas.
    pub fn variants<R: Read + Seek>(grain: &Grain<R>) -> Vec<String> {
        let variants = grain.element()["variants"].as_array();
        variants.into_iter().flatten().filter_map(|v| v["id"].as_str().map(String::from)).collect()
    }

    /// Lit un `.grain` sans variante, tel que `generate` l'écrit.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        Self::load(&mut Grain::open(std::io::Cursor::new(bytes))?, None)
    }

    /// Le ballon à cette fréquence. `None` : il ne la couvre pas.
    pub(crate) fn at(&self, f: f64) -> Option<Lines<'_>> {
        // Au-delà des 20 kHz de la table, un ballon fabriqué garde sa dernière valeur : l'arrêter
        // net ferait sonner la réponse écoutée.
        let f = if self.generated { f.clamp(self.frequencies[0], self.frequencies[self.frequencies.len() - 1]) } else { f };
        let after = self.frequencies.partition_point(|x| *x <= f).clamp(1, self.frequencies.len() - 1);
        let around = [self.frequencies[after - 1], self.frequencies[after]];
        // Tolérance : une fréquence tombée pile au bout de la table.
        if f < around[0] * (1.0 - 1e-9) || f > around[1] * (1.0 + 1e-9) {
            return None;
        }
        let drives = [self.drives[after - 1].as_deref()?, self.drives[after].as_deref()?];
        Some(Lines { sources: &self.speaker.sources, first: after - 1, around, drives, f })
    }

    /// Première et dernière fréquence où le ballon sert.
    pub fn band_hz(&self) -> [f64; 2] {
        let used = |i: &usize| self.drives[*i].is_some();
        let n = self.drives.len();
        let [first, last] = [(0..n).find(used), (0..n).rev().find(used)].map(|i| i.unwrap_or(0));
        [self.frequencies[first], self.frequencies[last]]
    }

    /// Toute la sphère est mesurée, symétries comprises.
    pub fn is_whole(&self) -> bool {
        self.speaker.sources.iter().all(|s| s.balloon.is_whole())
    }

    /// Fréquence jusqu'où ce point, à `range_m`, est en champ lointain de chaque source.
    /// `None` : dimensions inconnues.
    pub(crate) fn far_field_hz(&self, range_m: f64, speed: f64) -> Option<f64> {
        self.speaker.sources.iter().try_fold(f64::INFINITY, |low, s| Some(low.min(s.far_field_hz(range_m, speed)?)))
    }

    pub fn is_synthetic(&self) -> bool {
        self.speaker.synthetic
    }

    /// Fabriqué par l'application à partir d'une fiche ou de relevés.
    pub fn is_generated(&self) -> bool {
        self.generated
    }

    /// Ce que le calcul suppose, ou ne sait pas.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    fn suppositions(speaker: &Loudspeaker) -> Vec<String> {
        let mut out = speaker.notes.clone();
        let mut inputs: Vec<&str> = speaker.sources.iter().map(|s| s.input.as_str()).collect();
        inputs.sort_unstable();
        inputs.dedup();
        if inputs.len() > 1 {
            out.push(format!(
                "{} : entrées {} jouées à la même tension, sans filtre entre elles. Le raccord réel dépend du processeur",
                speaker.id, inputs.join(", "),
            ));
        }
        out
    }
}

/// Un ballon à une fréquence, prêt à lire dans toutes les directions.
pub(crate) struct Lines<'a> {
    sources: &'a [Source],
    /// Première des deux lignes de la table qui encadrent la fréquence.
    first: usize,
    around: [f64; 2],
    drives: [&'a [Complex]; 2],
    f: f64,
}

impl Lines<'_> {
    /// Comme `at_frequency`, sans trigonométrie quand la phase tourne à peine : ramené à sa
    /// source, c'est presque toujours le cas. À 0,1 radian, l'écart est de 0,01 dB.
    fn between(&self, [a, b]: [Complex; 2]) -> Complex {
        let turn = b * a.conj();
        if turn.im.abs() < 0.1 * turn.re {
            let t = ((self.f - self.around[0]) / (self.around[1] - self.around[0])).clamp(0.0, 1.0);
            return a * (1.0 - t) + b * t;
        }
        at_frequency(&self.around, &[a, b], self.f)
    }

    /// Pression en un point donné dans le repère de l'élément, m, sans l'absorption de l'air.
    /// `None` : une source n'est pas mesurée dans cette direction.
    pub fn pressure(&self, point: DVec3, wavenumber: f64) -> Option<Complex> {
        let mut sum = Complex::ZERO;
        for (i, s) in self.sources.iter().enumerate() {
            let drives = self.drives.map(|d| d[i]);
            if drives == [Complex::ZERO; 2] {
                continue;
            }
            let path = point - s.position;
            let toward = path.try_normalize().unwrap_or(DVec3::X);
            let stencil = s.balloon.stencil(s.orientation.inverse() * toward);
            if stencil.is_empty() {
                return None;
            }
            let read = s.balloon.at_pair(&stencil, self.first);
            let ends = [drives[0] * read[0], drives[1] * read[1]];
            let range = path.length().max(MIN_DISTANCE_M);
            sum += self.between(ends) * Complex::from_polar(1.0 / range, -wavenumber * range);
        }
        Some(sum)
    }
}
