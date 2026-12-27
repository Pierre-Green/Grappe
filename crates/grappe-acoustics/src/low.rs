//! Le grave d'une enceinte à guide, tel qu'un relevé de la voie « Grave » le donne : niveau
//! **et phase**, tout autour.
//!
//! Deux haut-parleurs écartés, dont un filtre passif coupe l'un plus bas, et deux évents : la
//! somme n'est ni omnidirectionnelle, ni symétrique, et son centre bouge avec la fréquence.
//! Un point au centre de la face avant et une correction en dB ne le rendraient pas. Le relevé
//! remplace donc la supposition, en complexe, et le raccord avec le guide se fait avec la
//! vraie phase.
//!
//! Tout est rapporté au centre de la face avant : `D(d)`, ce que le grave envoie de loin
//! vers `d`, comparé à ce qu'il envoie droit devant. De près, le micro ne voit pas la face avant
//! sous l'angle du plateau : sa vraie place est prise en compte.

use super::balloons::Complex;
use super::measured::{shape, Curve, Shape};
use super::source::{Mouth, Pattern};
use glam::DVec3;
use grappe_loudspeaker::set::{Levels, SPEED_OF_SOUND};
use grappe_loudspeaker::{axes, MeasurementSet, Mic, SpeakerData};
use std::f64::consts::TAU;

/// Sous ce niveau, vu du plus fort, l'axe est dans un creux : rien ne peut y être ramené.
const NULL_DB: f64 = -20.0;

/// Le relevé de grave d'une enceinte.
#[derive(Debug)]
pub struct Low {
    name: String,
    shape: Shape,
    mics: Vec<Mic>,
    /// Origine du relevé vue du centre de la face avant, m.
    origin: DVec3,
    /// Avant, gauche, haut de l'origine.
    axes: [DVec3; 3],
    /// Rayon de la sphère de micros, m.
    radius_m: f64,
    far_field: bool,
    has_phase: bool,
    /// Fréquences utilisables, chacune avec la valeur rapportée à la face avant de chaque micro.
    bands: Vec<(f64, Vec<Complex>)>,
    /// Fréquences écartées, l'axe y étant dans un creux.
    lost: usize,
}

/// Des positions et leur poids.
type Weights = Vec<(usize, f64)>;

impl Low {
    /// Seule une enceinte à guide a un grave à part.
    pub fn crossover_hz(pattern: Pattern) -> Option<f64> {
        if let Pattern::Guide(Mouth { omni_below_hz, .. }) = pattern { omni_below_hz } else { None }
    }

    /// Le relevé de cette fiche qui décrit son grave.
    pub fn set(pattern: Pattern, data: &SpeakerData) -> Option<&MeasurementSet> {
        Self::crossover_hz(pattern)?;
        data.measurements.iter().find(|m| m.is_low() && m.prediction_hz.is_some())
    }

    /// `front` : centre de la face avant, repère de l'enceinte, m. `None` : pas de relevé de grave.
    pub fn new(
        pattern: Pattern,
        data: &SpeakerData,
        front: DVec3,
        open: impl FnOnce(&MeasurementSet) -> Result<(Vec<Mic>, Levels), String>,
    ) -> Result<Option<Self>, String> {
        let Some((set, range)) = Self::set(pattern, data).and_then(|m| Some((m, m.prediction_hz?))) else { return Ok(None) };
        let fail = |why: &str| format!("relevé « {} » : {why}", set.name);
        let (mics, levels) = open(set)?;
        let n = mics.len();
        if n != levels.positions || levels.frequencies_hz.is_empty() || levels.phases_deg.as_ref().is_some_and(|p| p.len() != levels.db.len()) {
            return Err(fail("positions et niveaux ne vont pas ensemble"));
        }
        let on_axis = mics.iter().position(|m| m.plateau_deg < 1e-3);
        let axis = on_axis.ok_or_else(|| fail("il faut une position dans l'axe pour y ramener le grave"))?;
        let shape = shape(&mics, set.symmetry, Some(axis)).ok_or_else(|| fail("ni ballon, ni coupe horizontale ou verticale"))?;
        let place = data.origins.iter().find(|o| o.id == set.origin_id).ok_or_else(|| fail("son origine manque"))?;
        let mut low = Self {
            name: set.name.clone(),
            origin: DVec3::from(place.position_mm) / 1000.0 - front,
            axes: axes(place.azimuth_deg, place.elevation_deg),
            radius_m: mics[axis].distance_m,
            far_field: set.far_field,
            has_phase: levels.phases_deg.is_some(),
            bands: Vec::new(),
            lost: 0,
            shape, mics,
        };
        let weights = low.weights(DVec3::X, |i| !levels.db[i].is_nan());
        for (b, f) in levels.frequencies_hz.iter().map(|f| f64::from(*f)).enumerate() {
            let phases = levels.phases_deg.as_ref().map(|p| &p[b * n..(b + 1) * n]);
            // La phase n'est gardée que dans le grave.
            if f < range[0] || f > range[1] || phases.is_some_and(|p| p.iter().all(|v| v.is_nan())) {
                continue;
            }
            let values: Vec<Complex> = levels.band(b).iter().enumerate()
                .map(|(i, db)| low.referred(i, f, f64::from(*db), phases.map(|p| f64::from(p[i])))).collect();
            let front = product(&weights, &values);
            let loudest = values.iter().map(|v| v.norm()).filter(|v| v.is_finite()).fold(0.0, f64::max);
            if !front.is_finite() || front.norm() <= loudest * 10f64.powf(NULL_DB / 20.0) {
                low.lost += 1;
                continue;
            }
            low.bands.push((f, values.into_iter().map(|v| v / front).collect()));
        }
        if low.bands.is_empty() {
            return Err(fail("rien d'utilisable dans l'axe sur la bande demandée"));
        }
        Ok(Some(low))
    }

    fn mic(&self, i: usize) -> DVec3 {
        self.turned(self.mics[i].direction())
    }

    fn turned(&self, d: DVec3) -> DVec3 {
        self.axes[0] * d.x + self.axes[1] * d.y + self.axes[2] * d.z
    }

    /// Ce qu'enverrait la face avant, à 1 m et sans trajet, pour que ce micro lise cela.
    fn referred(&self, i: usize, f: f64, db: f64, phase_deg: Option<f64>) -> Complex {
        let (k, d) = (TAU * f / SPEED_OF_SOUND, self.mic(i));
        let (spread, path) = if self.far_field {
            (1.0, -d.dot(self.origin))
        } else {
            let r = self.mics[i].distance_m;
            let range = (self.origin + d * r).length();
            (range, range - r)
        };
        // Sans phase, seul le niveau parle : les voies sont tenues pour en phase partout.
        let phase = phase_deg.map_or(0.0, |p| p.to_radians() + k * path);
        Complex::from_polar(10f64.powf(db / 20.0) * spread, phase)
    }

    /// Les positions qui encadrent cette direction, vue de la face avant.
    fn weights(&self, d: DVec3, taken: impl Fn(usize) -> bool) -> Vec<Weights> {
        // Où la demi-droite partie de la face avant perce la sphère de micros.
        let seen = if self.far_field {
            d
        } else {
            let along = d.dot(self.origin);
            let inside = (along * along + self.radius_m * self.radius_m - self.origin.length_squared()).max(0.0);
            ((along + inside.sqrt()) * d - self.origin).normalize_or(d)
        };
        let d = DVec3::from(self.axes.map(|a| a.dot(seen)));
        let at = |curve: &Curve, angle: f64| curve.between(angle, &taken);
        match &self.shape {
            Shape::Balloon(rings) => {
                let plateau = d.x.clamp(-1.0, 1.0).acos().to_degrees();
                let roll = d.z.atan2(d.y).to_degrees().rem_euclid(360.0);
                let n = rings.len();
                let after = rings.partition_point(|r| r.0 <= roll);
                let (low, high) = (&rings[(after + n - 1) % n], &rings[after % n]);
                let span = (high.0 - low.0).rem_euclid(360.0);
                let t = if span > 0.0 { (roll - low.0).rem_euclid(360.0) / span } else { 0.0 };
                let part = |ring: &(f64, Curve), share: f64| at(&ring.1, plateau).into_iter().map(move |(i, w)| (i, w * share));
                vec![part(low, 1.0 - t).chain(part(high, t)).collect()]
            }
            // Deux coupes se multiplient, comme leurs dB s'ajoutent.
            Shape::Cuts { horizontal, vertical } => {
                let azimuth = d.y.atan2(d.x).to_degrees() * d.x.hypot(d.y);
                let elevation = d.z.clamp(-1.0, 1.0).asin().to_degrees();
                [(horizontal, azimuth), (vertical, elevation)].into_iter().filter_map(|(c, angle)| Some(at(c.as_ref()?, angle))).collect()
            }
        }
    }

    /// Ce que le grave envoie dans ces directions (longueur 1), une ligne par fréquence. Hors de
    /// ce qui est utilisable, la fréquence la plus proche sert, avec son décalage en mètres.
    pub(super) fn toward(&self, directions: &[DVec3], hz: &[f64]) -> Vec<Vec<Complex>> {
        // Une position manquante l'est à toutes les fréquences.
        let first = &self.bands[0].1;
        let weights: Vec<Vec<Weights>> = directions.iter().map(|d| self.weights(*d, |i| first[i].is_finite())).collect();
        hz.iter().map(|f| {
            let away = |b: &(f64, Vec<Complex>)| (b.0 / f).ln().abs();
            let (at, values) = self.bands.iter().min_by(|a, b| away(a).total_cmp(&away(b))).expect("au moins une bande");
            let ratio = f / at;
            weights.iter().map(|w| {
                let v = product(w, values);
                if (ratio - 1.0).abs() < 1e-3 { v } else { Complex::from_polar(v.norm(), v.arg() * ratio) }
            }).collect()
        }).collect()
    }

    pub(super) fn describe(&self, speaker: &str) -> String {
        let what = if self.has_phase { "niveau et phase" } else { "niveau seul, sans phase : le raccord avec le guide reste supposé en phase" };
        let around = match &self.shape {
            Shape::Balloon(_) => "",
            Shape::Cuts { .. } => " Deux coupes, ou une seule : le reste en est déduit.",
        };
        let lost = if self.lost > 0 { " Là où l'axe tombe dans un creux, la fréquence voisine la remplace." } else { "" };
        let [low, high] = [self.bands[0].0, self.bands[self.bands.len() - 1].0];
        format!("{speaker} : grave pris au relevé « {} », de {low:.0} à {high:.0} Hz ({what}).{around}{lost}", self.name)
    }
}

fn product(weights: &[Weights], values: &[Complex]) -> Complex {
    weights.iter().map(|w| w.iter().map(|(i, w)| values[*i] * *w).sum::<Complex>()).product()
}

