//! Une enceinte dans la scène, et ce qu'elle y rayonne : ses ballons, et eux seuls.
//!
//! Chaque enceinte a un ballon fabriqué à partir de sa fiche et de ses relevés, qui couvre
//! tout. Un ballon importé passe devant là où il est mesuré (`Balloons`).
//!
//! Le reste décrit ce que dit une fiche, dont `balloons::generate` tire le ballon :
//!
//! **Vertical d'un guide.** La bouche du guide est une ligne arquée (`D`, `R`) en phase.
//! `D` et `R` sont ceux identifiés sur les simulations du guide (`GuideMeasurement`) ;
//! `tests/source.rs` recoupe le modèle avec le relevé isophase.
//!
//! **Horizontal : PROVISOIRE.** `horizontal_attenuation_db` est une loi de forme
//! calée sur −3 dB à la demi-ouverture nominale, élargie vers le grave. Elle ne
//! vaut que là où aucun relevé horizontal ne la corrige.
//!
//! **Grave.** Sous `omni_below_hz`, ce sont les haut-parleurs de grave qui jouent :
//! une source omnidirectionnelle au centre de la face avant, sauf si un relevé la donne (`low`).

use super::balloons::directivity::{Directivity, Lines};
use super::sheet::{CabinetKind, SpeakerAcousticsModel, WaveguideFront};
use glam::DVec3;
use std::collections::HashMap;
use std::sync::Arc;

/// Bouche équivalente d'une enceinte.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mouth {
    pub height_m: f64,
    /// `None` : front plan.
    pub radius_m: Option<f64>,
    /// Demi-ouverture horizontale à −3 dB, degrés.
    pub half_coverage_deg: f64,
    /// Raccord avec les haut-parleurs de grave, omnidirectionnels, Hz.
    pub omni_below_hz: Option<f64>,
}

impl Mouth {
    pub fn from_model(a: &SpeakerAcousticsModel) -> Result<Self, String> {
        let (height_mm, radius_m) = match &a.guide_measurement {
            Some(g) => (g.acoustic_mouth_height_mm, g.wavefront_radius_m),
            None => {
                let sector = a.directivity_vertical.to_radians();
                let curved = a.wg_front == WaveguideFront::ConstantCurvature && sector > 0.0;
                (a.wg_output_height, curved.then(|| a.wg_output_height / 1000.0 / sector))
            }
        };
        if height_mm <= 0.0 || a.directivity_horizontal <= 0.0 {
            return Err("fiche acoustique incomplète (hauteur de bouche ou ouverture horizontale)".into());
        }
        Ok(Self {
            height_m: height_mm / 1000.0,
            radius_m,
            half_coverage_deg: a.directivity_horizontal / 2.0,
            omni_below_hz: a.omni_below_hz.filter(|f| *f > 0.0),
        })
    }
}

/// Comment une enceinte rayonne.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pattern {
    Guide(Mouth),
    /// Source ponctuelle, −6 dB aux demi-ouvertures (degrés), séparable entre
    /// horizontal et vertical. Loi de fiche, pas une mesure.
    Cone { half_horizontal_deg: f64, half_vertical_deg: f64 },
    Omni,
}

impl Pattern {
    /// Rayonnement d'une enceinte qui se vole, et sa bande utile.
    pub fn from_speaker(a: &SpeakerAcousticsModel) -> Result<(Self, Option<[f64; 2]>), String> {
        let Some(direct) = a.direct else {
            let low = (a.fs > 0.0).then_some([a.fs, f64::INFINITY]);
            return Ok((Pattern::Guide(Mouth::from_model(a)?), low));
        };
        let [low, high] = direct.band_hz;
        if !(low > 0.0 && low < high) {
            return Err("fiche acoustique incomplète (bande utile)".into());
        }
        let covered = a.directivity_horizontal > 0.0 && a.directivity_vertical > 0.0;
        if direct.kind == CabinetKind::PointSource && !covered {
            return Err("fiche acoustique incomplète (ouvertures)".into());
        }
        let pattern = Self::direct(direct.kind, a.directivity_horizontal, a.directivity_vertical);
        Ok((pattern, Some(direct.band_hz)))
    }

    /// Rayonnement d'une enceinte sans guide, ouvertures totales en degrés.
    pub fn direct(kind: CabinetKind, horizontal_deg: f64, vertical_deg: f64) -> Self {
        match kind {
            CabinetKind::Subwoofer => Pattern::Omni,
            CabinetKind::PointSource => Pattern::Cone {
                half_horizontal_deg: horizontal_deg / 2.0,
                half_vertical_deg: vertical_deg / 2.0,
            },
        }
    }
}

impl Pattern {
    /// Ce que l'enceinte perd dans cette direction (avant, gauche, haut, longueur 1), dB,
    /// sans compter la hauteur d'un guide, que ses sources élémentaires rendent.
    pub(super) fn attenuation_db(&self, d: DVec3, frequency_hz: f64) -> f64 {
        // Pondéré par la part horizontale de la direction : à la verticale de
        // l'enceinte l'azimut n'est plus défini, et la loi doit s'y éteindre
        // plutôt que d'y sauter.
        let azimuth = d.y.atan2(d.x).to_degrees() * d.x.hypot(d.y);
        match self {
            Pattern::Guide(mouth) => horizontal_attenuation_db(azimuth, frequency_hz, mouth.half_coverage_deg),
            Pattern::Cone { half_horizontal_deg, half_vertical_deg } => {
                let elevation = d.z.clamp(-1.0, 1.0).asin().to_degrees();
                let t = (azimuth / half_horizontal_deg).powi(2) + (elevation / half_vertical_deg).powi(2);
                off_axis_db(6.0 * t, frequency_hz)
            }
            Pattern::Omni => 0.0,
        }
    }
}

impl Mouth {
    /// Un point de la bouche, à `s` mètres de son milieu le long du front : hauteur, puis
    /// recul derrière la face avant.
    ///
    /// Ce recul vaut dans tous les azimuts : le guide ouvre le même front courbé partout. Pris
    /// vers l'arrière seulement, il ne compterait plus de côté, qui regagnerait ce que la
    /// courbure coûte à l'axe : 174° d'ouverture pour une fiche à 90°, à 16 kHz.
    pub(super) fn point(&self, s: f64) -> (f64, f64) {
        match self.radius_m {
            // Arc de longueur `D` : le sommet est sur la face avant.
            Some(r) => (r * (s / r).sin(), r * (1.0 - (s / r).cos())),
            None => (s, 0.0),
        }
    }
}

/// Ce que rayonne une enceinte.
#[derive(Clone, Debug)]
pub struct Balloons {
    /// Un ballon relevé ailleurs. Il l'emporte dans sa bande et ses directions.
    pub imported: Option<Arc<Directivity>>,
    /// Fabriqué à partir de la fiche et des relevés : il couvre tout.
    pub made: Arc<Directivity>,
}

impl Balloons {
    /// Celui qui décrit d'abord l'enceinte.
    pub fn main(&self) -> &Directivity {
        self.imported.as_ref().unwrap_or(&self.made)
    }
}

/// Les ballons des enceintes d'une scène, par identifiant de modèle.
#[derive(Debug, Default)]
pub struct BalloonLibrary {
    pub speakers: HashMap<String, Balloons>,
    /// Ce qui n'a pas pu être lu, une phrase chacun.
    pub problems: Vec<String>,
}

/// Une enceinte placée dans la scène : origine au centre de la face avant.
#[derive(Clone, Copy, Debug)]
pub struct PlacedSource<'a> {
    pub origin: DVec3,
    /// Centre de la caisse : l'origine du repère de ses ballons.
    pub center: DVec3,
    pub forward: DVec3,
    pub up: DVec3,
    pub balloons: &'a Balloons,
    /// Ce que dit la fiche : qui est un sub, qui a un guide, et où est son raccord.
    pub pattern: Pattern,
    /// Gain linéaire, filtre de la boîte compris ; négatif : polarité inversée.
    pub gain: f64,
    pub delay_s: f64,
    /// Bande utile de la fiche, Hz. `None` : sans coupure. Le ballon fabriqué la porte déjà ;
    /// elle ne coupe que le ballon importé.
    pub band_hz: Option<[f64; 2]>,
}

impl PlacedSource<'_> {
    pub fn is_sub(&self) -> bool {
        self.pattern == Pattern::Omni
    }

    /// Un guide a une voie aiguë à part : c'est elle que règlent les FIR de l'autofilter.
    pub fn is_guide(&self) -> bool {
        matches!(self.pattern, Pattern::Guide(_))
    }
}

/// Les deux voies d'un raccord Linkwitz-Riley du 4e ordre, module et phase : le grave,
/// puis l'aigu. Chacune est à −6 dB au raccord ; elles y sont en phase, et leur somme
/// tourne la phase sans changer le niveau.
pub fn crossover(at_hz: f64, f: f64) -> [Complex; 2] {
    let x = f / at_hz;
    // Butterworth du 2e ordre, deux fois : 1 / (1 − x² + j√2·x)².
    let one = Complex { re: 1.0, im: 0.0 }.over(Complex { re: 1.0 - x * x, im: std::f64::consts::SQRT_2 * x });
    let low = one.times(one);
    [low, low.scaled(x.powi(4))]
}

/// Réponse d'une bande utile : un passe-bande Linkwitz-Riley du 4e ordre, −6 dB aux deux
/// coupures. Une coupure haute infinie laisse passer tout l'aigu.
pub fn band_response([low, high]: [f64; 2], f: f64) -> Complex {
    crossover(low, f)[1].times(crossover(high, f)[0])
}

/// Atténuation horizontale (dB, positive) — loi provisoire, voir l'en-tête.
///
/// Parabolique en azimut, −3 dB à la demi-ouverture ; le guide perd le contrôle
/// sous 800 Hz (l'ouverture s'élargit) et l'atténuation arrière est plafonnée,
/// de 3 dB à 100 Hz jusqu'à 25 dB à partir de 1 kHz.
pub fn horizontal_attenuation_db(azimuth_deg: f64, frequency_hz: f64, half_coverage_deg: f64) -> f64 {
    off_axis_db(3.0 * (azimuth_deg / half_coverage_deg).powi(2), frequency_hz)
}

/// Atténuation hors axe d'une loi parabolique, élargie dans le grave et
/// plafonnée vers l'arrière.
fn off_axis_db(nominal_db: f64, frequency_hz: f64) -> f64 {
    let widening = (800.0 / frequency_hz).max(1.0);
    let t = (frequency_hz / 100.0).log10().clamp(0.0, 1.0);
    let ceiling = 3.0 + 22.0 * t;
    (nominal_db / widening).min(ceiling)
}

/// Un nombre complexe suffit ici à deux champs : pas de dépendance pour ça.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    pub fn add(&mut self, o: Complex) {
        self.re += o.re;
        self.im += o.im;
    }
    pub fn norm_sqr(self) -> f64 {
        self.re * self.re + self.im * self.im
    }
    pub fn times(self, o: Complex) -> Complex {
        Complex { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
    }
    pub fn over(self, o: Complex) -> Complex {
        self.times(Complex { re: o.re, im: -o.im }).scaled(1.0 / o.norm_sqr())
    }
    pub fn scaled(self, k: f64) -> Complex {
        Complex { re: self.re * k, im: self.im * k }
    }
    /// Sa phase seule, au module 1.
    pub fn turn(self) -> Complex {
        self.scaled(1.0 / self.norm_sqr().sqrt())
    }
}

/// Une enceinte à une fréquence donnée.
pub struct Radiator<'a> {
    source: PlacedSource<'a>,
    /// Ses ballons à cette fréquence, dans l'ordre où on les consulte, et ce qu'ils reçoivent.
    balloons: [Option<(Lines<'a>, Complex)>; 2],
    left: DVec3,
    wavenumber: f64,
    /// Absorption, en népers par mètre.
    absorption: f64,
    /// Retard, ramené à une distance, m.
    delay_m: f64,
}

/// Distance minimale pour l'absorption, m.
const MIN_DISTANCE_M: f64 = 0.1;

impl<'a> Radiator<'a> {
    pub fn new(source: PlacedSource<'a>, frequency_hz: f64, speed: f64, absorption_db_per_m: f64) -> Self {
        // La phase d'un ballon importé est mesurée : de la bande de la fiche, seul le niveau sert.
        let band = source.band_hz.map_or(1.0, |b| band_response(b, frequency_hz).norm_sqr().sqrt());
        let at = |d: &'a Directivity, level| Some((d.at(frequency_hz)?, Complex { re: level, im: 0.0 }));
        let Balloons { imported, made } = source.balloons;
        Self {
            balloons: [
                imported.as_ref().and_then(|d| at(d, if d.is_generated() { 1.0 } else { band })),
                at(made, 1.0),
            ],
            left: source.up.cross(source.forward),
            source,
            wavenumber: std::f64::consts::TAU * frequency_hz / speed,
            absorption: absorption_db_per_m / 8.685_889_638,
            delay_m: source.delay_s * speed,
        }
    }

    /// Tourne la phase de toute l'enceinte : les filtres IIR du timbre sont sur son entrée.
    pub fn turn(&mut self, phase: Complex) {
        for (_, level) in self.balloons.iter_mut().flatten() {
            *level = level.times(phase);
        }
    }

    /// Pression complexe au point, référence : 1 = une enceinte à front plan,
    /// dans l'axe, ramenée à 1 m.
    pub fn pressure(&self, point: DVec3) -> Complex {
        let d = point - self.source.center;
        let local = DVec3::new(d.dot(self.source.forward), d.dot(self.left), d.dot(self.source.up));
        let known = self.balloons.iter().flatten().find_map(|(lines, level)| Some((lines.pressure(local, self.wavenumber)?, level)));
        // Le ballon fabriqué couvre tout : le silence ne sert qu'à une fréquence hors de propos.
        let Some((p, level)) = known else { return Complex::default() };
        let (s, c) = (self.wavenumber * self.delay_m).sin_cos();
        // L'absorption varie peu d'un bout à l'autre d'une bouche de 0,5 m :
        // une seule distance par enceinte.
        let distance = (point - self.source.origin).length().max(MIN_DISTANCE_M);
        let k = self.source.gain * (-self.absorption * distance).exp();
        Complex { re: p.re, im: p.im }.times(Complex { re: c, im: -s }).times(*level).scaled(k)
    }
}
