//! Les relevés d'une enceinte, mis au service de son ballon.
//!
//! Le modèle de la fiche (`model`) reste la base : lui seul est juste à toute distance et
//! entre deux positions de micro. Un relevé le **corrige**, en dB, dans les
//! directions mesurées et seulement là. La correction est l'écart, au tiers
//! d'octave, entre le relevé et ce que le modèle donne à la place du micro.
//!
//! Un guide a des lobes : à 8 kHz, le sien tient dans un pas de 5°, et prolonger l'écart
//! jusqu'à la position voisine l'inventerait. L'écart y va donc, mais réduit d'autant.
//!
//! - **Ballon** (roulis tous les 45° ou moins) : corrigé en plateau et roulis.
//! - **Coupes** seules : l'horizontale corrige selon l'azimut, la verticale selon
//!   l'élévation, et les deux s'ajoutent. L'arrière ne vient que de l'horizontale.
//!
//! Une grille faite en horizontal et vertical ne donne que ses deux coupes : ses
//! autres positions ne tombent pas sur des rayons partant de l'axe.
//!
//! La phase et le niveau absolu ne servent pas : tout est ramené à l'axe. Le grave d'une
//! enceinte à guide fait exception, quand il a son propre relevé (`low`).

use super::model::Model;
use super::source::{Mouth, Pattern};
use grappe_loudspeaker::directivity::follows_rays;
use super::low::Low;
use grappe_loudspeaker::set::{Levels, BANDS_PER_OCTAVE, SPEED_OF_SOUND};
use grappe_loudspeaker::{Level, MeasurementSet, Mic, SpeakerData, Symmetry};
use glam::DVec3;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Sous ce niveau, relevé et modèle sont tenus pour égaux : le fond d'un creux n'est qu'une
/// affaire de bruit et de pas. Compté sous la perte de la fiche dans cette direction, qui
/// n'a pas de creux : l'arrière d'une enceinte, bien plus bas que l'axe, reste corrigé.
const FLOOR_DB: f64 = -25.0;
/// Au-delà, deux roulis voisins ne font pas un ballon.
const WIDEST_ROLL_GAP_DEG: f64 = 45.0;
/// Portée maximale d'une position isolée.
const WIDEST_REACH_DEG: f64 = 15.0;
/// Écart de roulis admis pour une coupe.
const CUT_TOLERANCE_DEG: f64 = 2.0;
/// Distance qui vaut l'infini pour une enceinte, m.
const FAR_M: f64 = 1000.0;
/// Bandes de part et d'autre du centre d'un tiers d'octave.
const HALF_THIRD: i64 = BANDS_PER_OCTAVE as i64 / 6;
/// Tables de 16 Hz à 16 kHz et au-delà, au pas des bandes d'un relevé.
const FIRST_BAND: i64 = -6 * BANDS_PER_OCTAVE as i64;
const BANDS: usize = 11 * BANDS_PER_OCTAVE;

fn band_index(f: f64) -> i64 {
    ((f / 1000.0).log2() * BANDS_PER_OCTAVE as f64).round() as i64
}

fn band_hz(k: i64) -> f64 {
    1000.0 * 2f64.powf(k as f64 / BANDS_PER_OCTAVE as f64)
}

/// Positions le long d'un angle croissant, degrés. `None` : l'axe, sans écart.
#[derive(Debug, Default)]
pub(super) struct Curve(Vec<(f64, Option<usize>)>);

impl Curve {
    fn new(points: impl Iterator<Item = (f64, usize)>, axis: Option<usize>) -> Self {
        let mut all = vec![(0.0, axis)];
        all.extend(points.filter(|p| p.0 != 0.0).map(|(a, i)| (a, Some(i))));
        // Tri stable : une position mesurée passe avant son image par symétrie.
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.dedup_by(|b, a| (b.0 - a.0).abs() < 1e-3);
        Self(all)
    }

    /// Les positions prises qui encadrent cet angle, et leur poids. Au-delà de la dernière,
    /// elle vaut pour la suite.
    pub fn between(&self, angle: f64, taken: impl Fn(usize) -> bool) -> Vec<(usize, f64)> {
        let usable = || self.0.iter().filter_map(|(a, i)| Some((*a, (*i).filter(|i| taken(*i))?)));
        let low = usable().take_while(|p| p.0 <= angle).last();
        let high = usable().find(|p| p.0 > angle);
        match (low, high) {
            (Some((a, i)), Some((b, j))) => {
                let t = (angle - a) / (b - a);
                vec![(i, 1.0 - t), (j, t)]
            }
            (one, other) => one.or(other).map(|(_, i)| (i, 1.0)).into_iter().collect(),
        }
    }

    /// Écart à cet angle, dB.
    fn at(&self, angle: f64, reach: Reach, gaps: &[f64]) -> f64 {
        let after = self.0.partition_point(|p| p.0 <= angle);
        let (low, high) = (after.checked_sub(1).map(|i| self.0[i]), self.0.get(after).copied());
        let step = low.zip(high).map_or(f64::INFINITY, |(l, h)| h.0 - l.0);
        let widest = step.min(WIDEST_REACH_DEG);
        let (reach, share) = match reach {
            Reach::Neighbour => (widest, 1.0),
            Reach::Lobe(h) => {
                // Au bout de la courbe, le pas est celui de ses deux dernières positions :
                // les deux bouts se valent.
                let end = |i: usize| Some(self.0.get(i + 1)?.0 - self.0[i].0);
                let step = if after == 0 { end(0) } else { self.0.len().checked_sub(2).filter(|i| after > *i + 1).and_then(end) };
                let widest = step.map_or(widest, |s| s.min(WIDEST_REACH_DEG));
                (widest, (h / widest).min(1.0))
            }
        };
        let gap = [low, high]
            .into_iter()
            .flatten()
            .map(|(a, index)| {
                let gap = index.map_or(0.0, |i| gaps[i]);
                let weight = (1.0 - (angle - a).abs() / reach).max(0.0);
                if gap.is_nan() { 0.0 } else { weight * gap }
            })
            .sum::<f64>();
        share * gap
    }
}

/// Jusqu'où porte l'écart relevé à une position.
#[derive(Clone, Copy, Debug)]
enum Reach {
    /// Jusqu'à la position voisine.
    Neighbour,
    /// De même, réduit à la part du pas que couvre ce demi-lobe, en degrés : une grille de
    /// ballon ne suivrait pas des pointes plus fines qu'elle.
    Lobe(f64),
}

impl Reach {
    fn times(self, k: f64) -> Self {
        match self {
            Reach::Neighbour => Reach::Neighbour,
            Reach::Lobe(h) => Reach::Lobe(h * k),
        }
    }
}

#[derive(Debug)]
pub(super) enum Shape {
    /// Par roulis croissant de 0 à 360, chacun en plateau.
    Balloon(Vec<(f64, Curve)>),
    Cuts { horizontal: Option<Curve>, vertical: Option<Curve> },
}

#[derive(Debug)]
struct Part {
    name: String,
    shape: Shape,
    range_hz: [f64; 2],
    mics: Vec<Mic>,
    levels: Levels,
    /// Position dans l'axe. `None` : le relevé est déjà ramené à l'axe.
    axis: Option<usize>,
    far_field: bool,
    /// Énergie du modèle à chaque position, l'axe valant 1 ; une par bande.
    model: Vec<OnceLock<Vec<f64>>>,
}

/// Ce que les relevés d'une enceinte corrigent.
#[derive(Debug)]
pub struct Measured {
    pattern: Pattern,
    parts: Vec<Part>,
    tables: Vec<OnceLock<Table>>,
}

/// Les écarts à une fréquence : par relevé, puis par position, dB.
#[derive(Debug)]
struct Table(Vec<Option<Vec<f64>>>);

/// La correction à une fréquence, prête à évaluer.
#[derive(Clone, Copy)]
pub(super) struct Correction<'a> {
    parts: &'a [Part],
    table: &'a Table,
    /// Demi-lobe d'une bouche vue de face, degrés.
    half_lobe: f64,
}

/// Les roulis où l'on retrouve cette position, elle-même d'abord.
fn images(roll: f64, symmetry: Symmetry) -> Vec<f64> {
    let (sides, heights) = match symmetry {
        Symmetry::None => (false, false),
        Symmetry::LeftRight => (true, false),
        Symmetry::TopBottom => (false, true),
        Symmetry::Quarter => (true, true),
    };
    let mut out = vec![roll];
    if sides {
        out.push(180.0 - roll);
    }
    if heights {
        out.extend(out.clone().iter().map(|r| -r));
    }
    out.iter().map(|r| r.rem_euclid(360.0)).collect()
}

pub(super) fn shape(mics: &[Mic], symmetry: Symmetry, axis: Option<usize>) -> Option<Shape> {
    let mut rings: BTreeMap<i64, Vec<(f64, usize)>> = BTreeMap::new();
    let mut back = None;
    for image in 0..4 {
        for (i, mic) in mics.iter().enumerate() {
            match mic.plateau_deg {
                p if p < 1e-3 => {}
                p if p > 180.0 - 1e-3 => back = back.or(Some(i)),
                p => {
                    if let Some(roll) = images(mic.roll_deg, symmetry).get(image) {
                        let key = (roll * 10.0).round() as i64 % 3600;
                        rings.entry(key).or_default().push((p, i));
                    }
                }
            }
        }
    }
    let rolls: Vec<f64> = rings.keys().map(|k| *k as f64 / 10.0).collect();
    let around = rolls.first().map_or(360.0, |first| first + 360.0 - rolls[rolls.len() - 1]);
    let widest = rolls.windows(2).map(|w| w[1] - w[0]).fold(around, f64::max);
    let pole = back.map(|i| (180.0, i));
    let rays = follows_rays(mics);
    if rays && widest <= WIDEST_ROLL_GAP_DEG {
        let ring = |(roll, points): (f64, Vec<(f64, usize)>)| (roll, Curve::new(points.into_iter().chain(pole), axis));
        return Some(Shape::Balloon(rolls.into_iter().zip(rings.into_values()).map(ring).collect()));
    }
    // Hors des rayons, une position voisine d'une coupe n'est pas dessus.
    let tolerance = if rays { CUT_TOLERANCE_DEG } else { 0.1 };
    // Côté positif à `roll`, négatif en face.
    let cut = |roll: f64, limit: f64| {
        let points: Vec<(f64, usize)> = rings
            .iter()
            .flat_map(|(key, points)| {
                let off = (*key as f64 / 10.0 - roll).rem_euclid(360.0);
                let sign = match off {
                    o if o.min(360.0 - o) <= tolerance => 1.0,
                    o if (o - 180.0).abs() <= tolerance => -1.0,
                    _ => 0.0,
                };
                points.iter().map(move |(p, i)| (sign * p, *i))
            })
            .filter(|p| p.0 != 0.0 && p.0.abs() <= limit)
            .collect();
        (!points.is_empty()).then(|| {
            let sides = [-180.0, 180.0].into_iter().filter(|s| limit >= 180.0 && points.iter().any(|p| p.0 * s > 0.0));
            let poles: Vec<_> = sides.filter_map(|s| Some((s, back?))).collect();
            Curve::new(points.into_iter().chain(poles), axis)
        })
    };
    let (horizontal, vertical) = (cut(0.0, 180.0), cut(90.0, 90.0));
    (horizontal.is_some() || vertical.is_some()).then_some(Shape::Cuts { horizontal, vertical })
}

impl Part {
    fn new(set: &MeasurementSet, range_hz: [f64; 2], mics: Vec<Mic>, levels: Levels) -> Result<Self, String> {
        let fail = |why: &str| Err(format!("relevé « {} » : {why}", set.name));
        if mics.len() != levels.positions || levels.frequencies_hz.is_empty() {
            return fail("positions et niveaux ne vont pas ensemble");
        }
        let axis = mics.iter().position(|m| m.plateau_deg < 1e-3);
        if axis.is_none() && set.level != Level::Relative {
            return fail("pas de position dans l'axe pour y ramener les niveaux");
        }
        let Some(shape) = shape(&mics, set.symmetry, axis) else {
            return fail("ni ballon, ni coupe horizontale ou verticale");
        };
        let model = levels.frequencies_hz.iter().map(|_| OnceLock::new()).collect();
        Ok(Self { name: set.name.clone(), shape, range_hz, mics, levels, axis, far_field: set.far_field, model })
    }

    fn model(&self, band: usize, pattern: Pattern) -> &[f64] {
        self.model[band].get_or_init(|| {
            let model = Model::new(pattern, None, self.levels.frequencies_hz[band].into(), SPEED_OF_SOUND);
            let energy = |direction: DVec3, distance: f64| model.pressure(direction * distance).norm_sqr();
            let distance = |mic: &Mic| if self.far_field { FAR_M } else { mic.distance_m };
            let axis = energy(DVec3::X, distance(&self.mics[self.axis.unwrap_or(0)]));
            self.mics.iter().map(|m| energy(m.direction(), distance(m)) / axis).collect()
        })
    }

    /// Écart à chaque position autour de cette fréquence ; NaN : pas mesurée.
    fn gaps(&self, k: i64, pattern: Pattern) -> Option<Vec<f64>> {
        let f = band_hz(k);
        if f < self.range_hz[0] || f > self.range_hz[1] {
            return None;
        }
        let first = band_index(self.levels.frequencies_hz[0].into());
        let n = self.mics.len();
        let (mut measured, mut model, mut total) = (vec![0.0; n], vec![0.0; n], 0.0);
        for offset in -HALF_THIRD..=HALF_THIRD {
            let Some(band) = usize::try_from(k + offset - first).ok().filter(|b| *b < self.model.len()) else {
                continue;
            };
            let weight = if offset.abs() == HALF_THIRD { 0.5 } else { 1.0 };
            total += weight;
            let levels = self.levels.band(band);
            let axis = self.axis.map_or(0.0, |i| levels[i]);
            for i in 0..n {
                measured[i] += weight * 10f64.powf(f64::from(levels[i] - axis) / 10.0);
            }
            for (sum, energy) in model.iter_mut().zip(self.model(band, pattern)) {
                *sum += weight * energy;
            }
        }
        // `max` ignorerait NaN, qui veut dire « pas mesurée ».
        let db = |energy: f64, floor: f64| {
            let db = 10.0 * (energy / total).log10();
            if db < floor { floor } else { db }
        };
        let gap = |i: usize| {
            let floor = FLOOR_DB - pattern.attenuation_db(self.mics[i].direction(), f);
            db(measured[i], floor) - db(model[i], floor)
        };
        (total > 0.0).then(|| (0..n).map(gap).collect())
    }

    fn cuts(&self) -> [bool; 2] {
        match &self.shape {
            Shape::Balloon(_) => [true, true],
            Shape::Cuts { horizontal, vertical } => [horizontal.is_some(), vertical.is_some()],
        }
    }
}

impl Measured {
    /// `None` si aucun relevé ne sert à la prédiction. `open` lit les positions et
    /// les niveaux d'un relevé.
    pub fn new(
        pattern: Pattern,
        data: &SpeakerData,
        mut open: impl FnMut(&MeasurementSet) -> Result<(Vec<Mic>, Levels), String>,
    ) -> Result<Option<Self>, String> {
        let mut parts = Vec::new();
        let low = Low::set(pattern, data).is_some();
        // Le grave a son relevé : ceux-ci ne corrigent que le guide. L'enceinte complète n'en dit
        // rien de sûr tant que le grave joue avec lui.
        let guide_alone = Low::crossover_hz(pattern).filter(|_| low).map_or(0.0, |f| 2.0 * f);
        let pattern = match pattern {
            Pattern::Guide(mouth) if low => Pattern::Guide(Mouth { omni_below_hz: None, ..mouth }),
            other => other,
        };
        for set in data.measurements.iter().filter(|m| !(low && m.is_low())) {
            if let Some(mut range) = set.prediction_hz {
                if set.is_whole() {
                    range[0] = range[0].max(guide_alone);
                }
                if range[0] >= range[1] {
                    continue;
                }
                let (mics, levels) = open(set)?;
                parts.push(Part::new(set, range, mics, levels)?);
            }
        }
        let tables = (0..BANDS).map(|_| OnceLock::new()).collect();
        Ok((!parts.is_empty()).then_some(Self { pattern, parts, tables }))
    }

    /// Calculée à la première demande, puis gardée.
    pub(super) fn at(&self, f: f64) -> Option<Correction<'_>> {
        let k = band_index(f);
        let slot = self.tables.get(usize::try_from(k - FIRST_BAND).ok()?)?;
        let table = slot.get_or_init(|| Table(self.parts.iter().map(|p| p.gaps(k, self.pattern)).collect()));
        let height = match self.pattern {
            Pattern::Guide(mouth) => mouth.height_m,
            _ => 0.0,
        };
        let half_lobe = (SPEED_OF_SOUND / f / height / 2.0).to_degrees();
        table.0.iter().any(Option::is_some).then_some(Correction { parts: &self.parts, table, half_lobe })
    }

    /// Une coupe horizontale est-elle mesurée ?
    pub(super) fn has_horizontal(&self) -> bool {
        self.parts.iter().any(|p| p.cuts()[0])
    }

    /// Une phrase par relevé utilisé, avec ce qu'il laisse au modèle.
    pub(super) fn describe(&self, speaker: &str) -> Vec<String> {
        let hz = |f: f64| if f < 1000.0 { format!("{f:.0} Hz") } else { format!("{} kHz", (f / 100.0).round() / 10.0).replace('.', ",") };
        let sentence = |p: &Part| {
            let what = match p.cuts() {
                [true, true] => "directivité horizontale et verticale",
                [true, false] => "directivité horizontale",
                _ => "directivité verticale",
            };
            let [low, high] = p.range_hz;
            let widest = p.mics.iter().map(|m| m.plateau_deg).fold(0.0, f64::max);
            let rest = if p.cuts()[0] && widest < 180.0 - WIDEST_REACH_DEG {
                format!(" Au-delà de ±{widest:.0}° et hors de cette bande, l'horizontale reste une loi provisoire.")
            } else {
                String::new()
            };
            let sphere = |o: &&Part| matches!(o.shape, Shape::Balloon(_)) && o.range_hz[0] < high && o.range_hz[1] > low;
            let hidden = match self.parts.iter().find(sphere) {
                Some(o) if matches!(p.shape, Shape::Cuts { .. }) => format!(
                    " De {} à {}, le relevé « {} », qui fait le tour, passe devant.", hz(o.range_hz[0].max(low)), hz(o.range_hz[1].min(high)), o.name,
                ),
                _ => String::new(),
            };
            format!("{speaker} : {what} recalée sur le relevé « {} », de {} à {}.{rest}{hidden}", p.name, hz(low), hz(high))
        };
        self.parts.iter().map(sentence).collect()
    }
}

impl Correction<'_> {
    /// Ce qu'il faut ajouter au modèle dans cette direction (avant, gauche, haut,
    /// longueur 1), dB, assez lisse pour être rangé dans un ballon. Le premier relevé de la
    /// liste l'emporte.
    pub fn db(&self, d: DVec3) -> f64 {
        self.gap(d, Reach::Lobe(self.half_lobe))
    }

    fn gap(&self, d: DVec3, reach: Reach) -> f64 {
        let used = || self.parts.iter().zip(&self.table.0).filter_map(|(p, g)| Some((&p.shape, g.as_ref()?)));
        for (shape, gaps) in used() {
            if let Shape::Balloon(rings) = shape {
                return self.balloon(rings, gaps, d, reach);
            }
        }
        let flat = d.x.hypot(d.y);
        // Même extinction à la verticale que la loi horizontale du modèle.
        let azimuth = d.y.atan2(d.x).to_degrees() * flat;
        let elevation = d.z.clamp(-1.0, 1.0).asin().to_degrees();
        let first = |pick: fn(&Shape) -> Option<&Curve>, angle: f64, reach: Reach| {
            let mut curves = used().filter_map(|(s, g)| Some((pick(s)?, g)));
            curves.next().map_or(0.0, |(c, g)| c.at(angle, reach, g))
        };
        first(|s| if let Shape::Cuts { horizontal, .. } = s { horizontal.as_ref() } else { None }, azimuth, Reach::Neighbour)
            + first(|s| if let Shape::Cuts { vertical, .. } = s { vertical.as_ref() } else { None }, elevation, reach)
    }

    fn balloon(&self, rings: &[(f64, Curve)], gaps: &[f64], d: DVec3, reach: Reach) -> f64 {
        let plateau = d.x.clamp(-1.0, 1.0).acos().to_degrees();
        let roll = d.z.atan2(d.y).to_degrees().rem_euclid(360.0);
        let n = rings.len();
        let after = rings.partition_point(|r| r.0 <= roll);
        let (low, high) = (&rings[(after + n - 1) % n], &rings[after % n]);
        let span = (high.0 - low.0).rem_euclid(360.0);
        let t = if span > 0.0 { (roll - low.0).rem_euclid(360.0) / span } else { 0.0 };
        // La bouche est haute et étroite : vue de côté, son lobe s'élargit.
        let at = |ring: &(f64, Curve)| {
            ring.1.at(plateau, reach.times(1.0 / ring.0.to_radians().sin().abs().max(1e-6)), gaps)
        };
        at(low) * (1.0 - t) + at(high) * t
    }
}
