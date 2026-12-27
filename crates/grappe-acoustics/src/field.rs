//! Le champ direct : la somme de tout ce qui joue, en un point et dans une bande.

use super::air::Atmosphere;
use super::autofilter::FilterSet;
use super::fir::Fir;
use super::matrix::{Channel, Matrix};
use super::scene::{Phase, PlacedSystem, SoundScene};
use super::source::{Complex, PlacedSource, Radiator};
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// Bandes d'octave sommées par la lecture large bande.
const WIDE_BANDS_HZ: [f64; 7] = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];

/// Fréquences calculées par bande, réparties en log puis moyennées en énergie.
const LINES_PER_BAND: usize = 5;

/// Plancher de niveau, dB : garde les zéros du champ représentables en JSON.
const FLOOR_DB: f64 = -200.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BandSelection {
    /// Tiers d'octave centré sur la fréquence.
    #[serde(rename_all = "camelCase")]
    ThirdOctave { frequency_hz: f64 },
    /// Octaves de 125 Hz à 8 kHz, énergie égale par octave (bruit rose), sans
    /// pondération.
    Wide,
}

impl BandSelection {
    /// Fréquences à calculer ; toutes ont le même poids en énergie.
    pub(super) fn lines(&self) -> Result<Vec<f64>, String> {
        let around = |center: f64, octaves: f64| {
            (0..LINES_PER_BAND).map(move |i| {
                let t = (i as f64 + 0.5) / LINES_PER_BAND as f64 - 0.5;
                center * 2f64.powf(t * octaves)
            })
        };
        match *self {
            BandSelection::ThirdOctave { frequency_hz } => {
                if !(25.0..=16_000.0).contains(&frequency_hz) {
                    return Err("fréquence hors domaine : 25 Hz à 16 kHz".into());
                }
                Ok(around(frequency_hz, 1.0 / 3.0).collect())
            }
            BandSelection::Wide => Ok(WIDE_BANDS_HZ.iter().flat_map(|&f| around(f, 1.0)).collect()),
        }
    }
}

fn to_db(energy: f64) -> f64 {
    (10.0 * energy.log10()).max(FLOOR_DB)
}

/// Jusqu'ici tout ce qui joue se somme en complexe ; une octave plus haut, les groupes se
/// somment en énergie.
const COHERENT_BELOW_HZ: f64 = 160.0;

/// Part de la somme complexe entre groupes, de 1 à 0. Dans le grave, le raccord entre subs
/// et têtes dépend de leurs phases, et une frange d'interférence est assez large pour se
/// lire sur une grille.
fn coherence(f: f64) -> f64 {
    let octaves = (f / COHERENT_BELOW_HZ).log2().clamp(0.0, 1.0);
    0.5 + 0.5 * (std::f64::consts::PI * octaves).cos()
}

/// Le déphasage d'un son en retard de `s` secondes.
fn late(f: f64, s: f64) -> Complex {
    let (sin, cos) = (std::f64::consts::TAU * f * s).sin_cos();
    Complex { re: cos, im: -sin }
}

/// Des enceintes dont la phase relative compte à toute fréquence.
struct Group<'a> {
    /// La grappe ou l'enceinte ; `None` pour les subs, sommés tous ensemble.
    id: Option<&'a str>,
    playing: Vec<Playing<'a>>,
}

impl Group<'_> {
    /// Instant où elle se fait d'abord entendre en un point, s, retards compris.
    fn first_s(&self, point: DVec3, speed: f64) -> f64 {
        self.playing.iter().map(|p| p.arrival_s(point, speed)).fold(f64::INFINITY, f64::min)
    }

    /// Le côté qu'elle joue ; `None` : tous.
    fn side(&self) -> Option<usize> {
        self.playing.first().and_then(|p| Matrix::side(&p.sends))
    }

    /// Sa polarité : celle de sa première enceinte, un montage en inverse d'autres exprès.
    fn sign(&self) -> f64 {
        self.playing.first().map_or(1.0, |p| p.source.gain.signum())
    }
}

pub(crate) struct Playing<'a> {
    /// La grappe ou l'enceinte posée dont elle fait partie.
    pub system: &'a str,
    pub source: &'a PlacedSource<'a>,
    /// `None` : sans filtre.
    fir: Option<Fir>,
    /// Reçoit la correction commune : tout ce que règle l'autofilter.
    equalized: bool,
    /// Gain de chaque canal du programme, pour l'écoute.
    pub sends: [f64; Channel::ALL.len()],
}

impl Playing<'_> {
    fn arrival_s(&self, point: DVec3, speed: f64) -> f64 {
        (point - self.source.origin).length() / speed + self.source.delay_s
    }
}

/// Tout ce qui joue dans une scène, filtres compris.
///
/// Les enceintes d'une même grappe se somment **en complexe** : c'est leur
/// cohérence qui fait la directivité. Les subs aussi, tous ensemble, volés ou posés : leur
/// longueur d'onde est du même ordre que leur écartement, et c'est justement
/// leur interférence qu'on règle. Entre ces groupes, la somme est complexe dans le grave
/// (`coherence`), puis **en énergie** : l'interférence gauche/droite est un peigne qui change tous les quelques
/// centimètres, l'afficher sur une grille ne montrerait que le
/// sous-échantillonnage de la grille.
///
/// **Phase idéale** (`Phase`) : les groupes arrivent partout ensemble et en phase, quels
/// que soient leurs retards et leurs polarités. Dans le grave, leurs amplitudes s'ajoutent donc
/// sans jamais s'annuler. Par côté, c'est vrai de ceux qui jouent le même canal : la gauche et
/// la droite gardent leur écart de distance, et ce qui joue les deux se cale sur l'ensemble,
/// à l'écoute sur le côté le plus proche. Chaque montage de subs est alors un groupe : ce qu'il annule à
/// l'arrière est voulu, comme la directivité d'une grappe.
pub(crate) struct Field<'a> {
    groups: Vec<Group<'a>>,
    filters: Option<&'a FilterSet>,
    atmosphere: Atmosphere,
    phase: Phase,
}

impl<'a> Field<'a> {
    pub fn new(scene: &'a SoundScene<'a>, filters: Option<&'a FilterSet>) -> Self {
        let alone = |system: &PlacedSystem<'a>, source| Playing { system: system.id, source, fir: None, equalized: false, sends: system.matrix.gains() };
        let mut groups: Vec<Group> = Vec::new();
        for array in scene.active_arrays() {
            let firs = filters.and_then(|f| f.firs(array.id, array.sources.len(), &scene.autofilter));
            let mut firs = firs.map(Vec::into_iter);
            let mut group = Vec::new();
            for source in &array.sources {
                let fir = firs.as_mut().and_then(Iterator::next);
                if source.is_guide() {
                    group.push(Playing { system: array.id, source, fir, equalized: true, sends: array.matrix.gains() });
                } else if !source.is_sub() {
                    group.push(alone(array, source));
                }
            }
            groups.push(Group { id: Some(array.id), playing: group });
        }
        // Tous les subs, volés ou posés, forment un seul groupe ; en phase idéale, un par grappe ou montage.
        let subs = scene.active().map(|s| s.sources.iter().filter(|p| p.is_sub()).map(|p| alone(s, p)).collect::<Vec<_>>());
        if scene.phase != Phase::Real {
            groups.extend(subs.map(|playing| Group { id: None, playing }));
        } else {
            groups.push(Group { id: None, playing: subs.flatten().collect() });
        }
        for cabinet in scene.active_cabinets() {
            let firs = filters.and_then(|f| f.firs(cabinet.id, cabinet.sources.len(), &scene.autofilter));
            let mut firs = firs.map(Vec::into_iter);
            let mut group = Vec::new();
            for source in &cabinet.sources {
                let fir = firs.as_mut().and_then(Iterator::next);
                if !source.is_sub() {
                    group.push(Playing { fir, equalized: true, ..alone(cabinet, source) });
                }
            }
            groups.push(Group { id: Some(cabinet.id), playing: group });
        }
        groups.retain(|g| !g.playing.is_empty());
        Self { groups, filters, atmosphere: scene.atmosphere, phase: scene.phase }
    }

    /// Rien ne joue : il n'y a pas de niveau à calculer.
    pub fn is_silent(&self) -> bool {
        self.groups.is_empty()
    }

    /// Le champ de chaque grappe ou enceinte prise seule, subs exclus.
    pub fn split(self) -> Vec<(&'a str, Field<'a>)> {
        let Self { groups, filters, atmosphere, phase } = self;
        groups
            .into_iter()
            .filter_map(|g| Some((g.id?, Field { groups: vec![g], filters, atmosphere, phase })))
            .collect()
    }

    fn radiators(&self, f: f64) -> Vec<Vec<Radiator<'a>>> {
        let speed = self.atmosphere.speed_of_sound();
        let absorption = self.atmosphere.absorption_db_per_m(f);
        let common = self.filters.map_or(1.0, |s| 10f64.powf(s.common_db_at(f) / 20.0));
        // Les FIR sont à phase linéaire, leur retard compensé ; les IIR du timbre non.
        let low_eq = self.filters.map_or(&[][..], |s| &s.low_eq);
        let turned = low_eq.iter().fold(Complex { re: 1.0, im: 0.0 }, |all, p| all.times(p.response(f).turn()));
        let one = |p: &Playing<'a>| {
            let shared = if p.equalized { common } else { 1.0 };
            let filter = p.fir.as_ref().map_or(1.0, |h| h.gain_at(f));
            let source = PlacedSource { gain: p.source.gain * shared * filter, ..*p.source };
            let mut radiator = Radiator::new(source, f, speed, absorption);
            if p.equalized {
                radiator.turn(turned);
            }
            radiator
        };
        self.groups.iter().map(|g| g.playing.iter().map(one).collect()).collect()
    }

    /// Toutes les enceintes qui jouent.
    pub fn playing(&self) -> impl Iterator<Item = &Playing<'a>> {
        self.groups.iter().flat_map(|g| &g.playing)
    }

    /// Ce que chaque enceinte apporte en un point à une fréquence : elle, et sa pression.
    /// En phase idéale, chaque groupe y arrive à l'heure de son côté, dans la même polarité.
    pub fn each_pressure(&self, point: DVec3, f: f64, mut take: impl FnMut(&Playing<'a>, Complex)) {
        let speed = self.atmosphere.speed_of_sound();
        let sides = self.sides_s(point);
        for (group, radiators) in self.groups.iter().zip(self.radiators(f)) {
            let turn = match self.phase {
                Phase::Real => Complex { re: 1.0, im: 0.0 },
                _ => late(f, self.start_s(group, &sides) - group.first_s(point, speed)).scaled(group.sign()),
            };
            for (p, r) in group.playing.iter().zip(radiators) {
                take(p, r.pressure(point).times(turn));
            }
        }
    }

    /// Instant où le son de chaque enceinte arrive en un point, s, retard compris. En phase
    /// idéale, chaque groupe commence à l'heure de son côté.
    pub fn arrivals_s(&self, point: DVec3) -> impl Iterator<Item = (&Playing<'a>, f64)> {
        let speed = self.atmosphere.speed_of_sound();
        let sides = self.sides_s(point);
        self.groups.iter().flat_map(move |g| {
            let moved = if self.phase == Phase::Real { 0.0 } else { self.start_s(g, &sides) - g.first_s(point, speed) };
            g.playing.iter().map(move |p| (p, p.arrival_s(point, speed) + moved))
        })
    }

    /// Quand chaque côté arrive en un point, s : le temps de trajet depuis son enceinte la plus
    /// proche, sans les retards. Infini : personne n'y joue.
    fn sides_s(&self, point: DVec3) -> [f64; Channel::ALL.len()] {
        let mut out = [f64::INFINITY; Channel::ALL.len()];
        for g in &self.groups {
            let Some(side) = g.side() else { continue };
            let nearest = g.playing.iter().map(|p| (point - p.source.origin).length()).fold(f64::INFINITY, f64::min);
            out[side] = out[side].min(nearest / self.atmosphere.speed_of_sound());
        }
        out
    }

    /// Quand un groupe doit arriver, en phase idéale. Ce qui joue tous les canaux suit le côté
    /// le plus proche.
    fn start_s(&self, group: &Group, sides: &[f64; Channel::ALL.len()]) -> f64 {
        let nearest = || sides.iter().copied().fold(f64::INFINITY, f64::min);
        let start = if self.phase == Phase::Sides { group.side().map_or_else(nearest, |i| sides[i]) } else { 0.0 };
        if start.is_finite() { start } else { 0.0 }
    }

    /// Niveau en chaque point, dB, énergie moyennée sur les fréquences données.
    pub fn levels_db(&self, points: &[DVec3], lines: &[f64]) -> Vec<f64> {
        let radiators: Vec<_> = lines.iter().map(|&f| (f, self.radiators(f))).collect();
        let at = |p: DVec3| -> f64 {
            let sides = self.sides_s(p);
            let total: f64 = radiators
                .iter()
                .map(|(f, groups)| {
                    // `together` : l'amplitude de ce qui s'ajoute toujours en phase au reste.
                    let (mut all, mut together, mut energy) = (Complex::default(), 0.0, 0.0);
                    for (group, from) in groups.iter().zip(&self.groups) {
                        let mut sum = Complex::default();
                        group.iter().for_each(|r| sum.add(r.pressure(p)));
                        let side = if self.phase == Phase::Sides { from.side() } else { None };
                        match (self.phase, side) {
                            (Phase::Real, _) => all.add(sum),
                            (_, Some(i)) => all.add(late(*f, sides[i]).scaled(sum.norm_sqr().sqrt())),
                            _ => together += sum.norm_sqr().sqrt(),
                        }
                        energy += sum.norm_sqr();
                    }
                    let (coherent, all) = (coherence(*f), all.norm_sqr().sqrt() + together);
                    coherent * all * all + (1.0 - coherent) * energy
                })
                .sum();
            to_db(total / lines.len() as f64)
        };
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let chunk = points.len().div_ceil(threads).max(1);
        let mut out = vec![0.0; points.len()];
        std::thread::scope(|scope| {
            for (inputs, outputs) in points.chunks(chunk).zip(out.chunks_mut(chunk)) {
                let at = &at;
                scope.spawn(move || {
                    for (p, o) in inputs.iter().zip(outputs) {
                        *o = at(*p);
                    }
                });
            }
        });
        out
    }
}
