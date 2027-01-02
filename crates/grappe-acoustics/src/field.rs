//! Le champ : la somme de tout ce qui joue et de ses premières réflexions, en un point et dans
//! une bande.

use super::air::Atmosphere;
use super::autofilter::FilterSet;
use super::fir::Fir;
use super::matrix::{Channel, Matrix};
use super::reflection::{Path, Reaction, Reflections};
use super::scene::{Phase, PlacedSystem, SoundScene};
use super::source::{Complex, PlacedSource, Radiator};
use glam::DVec3;
use grappe_wave::Waves;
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

/// Ce qu'une enceinte envoie en un point par un trajet réfléchi.
fn reflected(radiator: &Radiator, path: &Path, origin: DVec3, reactions: &[Reaction], f: f64, speed: f64) -> Complex {
    let kept = path.kept(reactions, f, (path.toward - origin).length(), speed);
    radiator.pressure(path.toward).times(Complex { re: kept.re, im: kept.im })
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
///
/// **Réflexions.** Ce qu'un plan renvoie d'une grappe se somme en complexe, puis s'ajoute au
/// reste comme un groupe de plus : avec sa phase dans le grave, en énergie au-dessus. En phase
/// idéale, elles gardent leur vrai retard sur le son direct de leur groupe.
pub(crate) struct Field<'a> {
    groups: Vec<Group<'a>>,
    filters: Option<&'a FilterSet>,
    atmosphere: Atmosphere,
    phase: Phase,
    /// `None` : champ direct seul.
    reflections: Option<&'a Reflections<'a>>,
    /// Remplace tout le reste aux fréquences qu'il couvre.
    waves: Option<&'a Waves>,
}

/// Un trajet du son, d'une enceinte à un point.
pub(crate) struct Route {
    group: usize,
    source: usize,
    /// D'où il semble venir.
    pub from: DVec3,
    /// Instant d'arrivée, s, retard compris. En phase idéale, chaque groupe commence à l'heure
    /// de son côté.
    pub at_s: f64,
    path: Option<Path>,
}

impl Route {
    pub fn is_direct(&self) -> bool {
        self.path.is_none()
    }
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
        let reflections = Some(&scene.reflections).filter(|r| !r.is_empty());
        Self { groups, filters, atmosphere: scene.atmosphere, phase: scene.phase, reflections, waves: scene.usable_waves() }
    }

    /// Rien ne joue : il n'y a pas de niveau à calculer.
    pub fn is_silent(&self) -> bool {
        self.groups.is_empty()
    }

    /// Le champ direct de chaque grappe ou enceinte prise seule, subs exclus.
    pub fn split(self) -> Vec<(&'a str, Field<'a>)> {
        let Self { groups, filters, atmosphere, phase, .. } = self;
        groups
            .into_iter()
            .filter_map(|g| Some((g.id?, Field { groups: vec![g], filters, atmosphere, phase, reflections: None, waves: None })))
            .collect()
    }

    fn radiators(&self, f: f64) -> Vec<Vec<Radiator<'a>>> {
        let shared = self.shared(f);
        self.groups.iter().map(|g| g.playing.iter().map(|p| self.tuned(p, f, shared)).collect()).collect()
    }

    /// Une seule enceinte, filtres compris.
    pub fn radiator(&self, p: &Playing<'a>, f: f64) -> Radiator<'a> {
        self.tuned(p, f, self.shared(f))
    }

    /// Le gain et la phase que reçoit tout ce que règle l'autofilter.
    fn shared(&self, f: f64) -> (f64, Complex) {
        let common = self.filters.map_or(1.0, |s| 10f64.powf(s.common_db_at(f) / 20.0));
        // Les FIR sont à phase linéaire, leur retard compensé ; les IIR du timbre non.
        let low_eq = self.filters.map_or(&[][..], |s| &s.low_eq);
        (common, low_eq.iter().fold(Complex { re: 1.0, im: 0.0 }, |all, p| all.times(p.response(f).turn())))
    }

    fn tuned(&self, p: &Playing<'a>, f: f64, (common, turned): (f64, Complex)) -> Radiator<'a> {
        let shared = if p.equalized { common } else { 1.0 };
        let filter = p.fir.as_ref().map_or(1.0, |h| h.gain_at(f));
        let source = PlacedSource { gain: p.source.gain * shared * filter, ..*p.source };
        let mut radiator = Radiator::new(source, f, self.atmosphere.speed_of_sound(), self.atmosphere.absorption_db_per_m(f));
        if p.equalized {
            radiator.turn(turned);
        }
        radiator
    }

    /// Toutes les enceintes qui jouent.
    pub fn playing(&self) -> impl Iterator<Item = &Playing<'a>> {
        self.groups.iter().flat_map(|g| &g.playing)
    }

    /// Tous les trajets du son jusqu'à un point : le direct de chaque enceinte, puis ses réflexions.
    pub fn routes(&self, point: DVec3) -> Vec<Route> {
        let speed = self.atmosphere.speed_of_sound();
        let sides = self.sides_s(point);
        let mut out = Vec::new();
        for (group, g) in self.groups.iter().enumerate() {
            let moved = if self.phase == Phase::Real { 0.0 } else { self.start_s(g, &sides) - g.first_s(point, speed) };
            for (source, p) in g.playing.iter().enumerate() {
                out.push(Route { group, source, from: p.source.origin, at_s: p.arrival_s(point, speed) + moved, path: None });
                if let Some(r) = self.reflections {
                    r.paths(p.source.origin, point, speed, |path| {
                        out.push(Route { group, source, from: path.image, at_s: p.arrival_s(path.toward, speed) + moved, path: Some(path) });
                    });
                }
            }
        }
        out
    }

    /// Ce que chaque trajet apporte à une fréquence, `routes` venant du même point. En phase
    /// idéale, chaque groupe y arrive à l'heure de son côté, dans la même polarité.
    pub fn each_pressure(&self, point: DVec3, routes: &[Route], f: f64, mut take: impl FnMut(&Route, &Playing<'a>, Complex)) {
        let speed = self.atmosphere.speed_of_sound();
        let sides = self.sides_s(point);
        let radiators = self.radiators(f);
        let reactions = self.reflections.map(|r| r.reactions(f)).unwrap_or_default();
        let turns: Vec<Complex> = self
            .groups
            .iter()
            .map(|group| match self.phase {
                Phase::Real => Complex { re: 1.0, im: 0.0 },
                _ => late(f, self.start_s(group, &sides) - group.first_s(point, speed)).scaled(group.sign()),
            })
            .collect();
        for route in routes {
            let (radiator, playing) = (&radiators[route.group][route.source], &self.groups[route.group].playing[route.source]);
            let p = match &route.path {
                None => radiator.pressure(point),
                Some(path) => reflected(radiator, path, playing.source.origin, &reactions, f, speed),
            };
            take(route, playing, p.times(turns[route.group]));
        }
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
        let speed = self.atmosphere.speed_of_sound();
        let reactions = |f| self.reflections.map(|r| r.reactions(f)).unwrap_or_default();
        let radiators: Vec<_> = lines.iter().map(|&f| (f, self.radiators(f), reactions(f))).collect();
        // Par fréquence : son rang dans le calcul d'ondes.
        let covered: Vec<Option<usize>> = lines.iter().map(|f| self.waves?.lines_hz().iter().position(|l| (l / f - 1.0).abs() < 1e-9)).collect();
        let at = |p: DVec3| -> f64 {
            let waves = self.waves.filter(|_| covered.iter().any(Option::is_some)).and_then(|w| w.at(p));
            if let Some((w, true)) = waves.as_ref().map(|w| (w, covered.iter().all(Option::is_some))) {
                return to_db(covered.iter().flatten().map(|i| w[*i].norm_sqr()).sum::<f64>() / lines.len() as f64);
            }
            let sides = self.sides_s(p);
            // Par groupe : l'enceinte et son trajet. Les mêmes à toutes les fréquences.
            let paths: Vec<Vec<(usize, Path)>> = self.reflections.map_or_else(Vec::new, |r| {
                let of = |g: &Group| {
                    let mut out = Vec::new();
                    for (i, one) in g.playing.iter().enumerate() {
                        r.paths(one.source.origin, p, speed, |path| out.push((i, path)));
                    }
                    // Par suite de plans, pour les sommer ensemble.
                    out.sort_by_key(|(_, path)| path.way);
                    out
                };
                self.groups.iter().map(of).collect()
            });
            let total: f64 = radiators
                .iter()
                .zip(&covered)
                .map(|((f, groups, reactions), covered)| {
                    if let Some((w, i)) = waves.as_ref().zip(*covered) {
                        return w[i].norm_sqr();
                    }
                    // `together` : l'amplitude de ce qui s'ajoute toujours en phase au reste, et
                    // `echoes` ses réflexions, comptées depuis cette phase.
                    let (mut all, mut together, mut energy) = (Complex::default(), 0.0, 0.0);
                    let mut echoes = Complex::default();
                    for (i, (group, from)) in groups.iter().zip(&self.groups).enumerate() {
                        let mut sum = Complex::default();
                        group.iter().for_each(|r| sum.add(r.pressure(p)));
                        let mut back = Complex::default();
                        for same in paths.get(i).map_or(&[][..], Vec::as_slice).chunk_by(|a, b| a.1.way == b.1.way) {
                            let mut one = Complex::default();
                            same.iter().for_each(|(s, path)| one.add(reflected(&group[*s], path, from.playing[*s].source.origin, reactions, *f, speed)));
                            energy += one.norm_sqr();
                            back.add(one);
                        }
                        let size = sum.norm_sqr().sqrt();
                        // Ramène une réflexion à la phase du son direct de son groupe.
                        let turn = if size > 0.0 { Complex { re: sum.re / size, im: -sum.im / size } } else { Complex { re: 1.0, im: 0.0 } };
                        let side = if self.phase == Phase::Sides { from.side() } else { None };
                        match (self.phase, side) {
                            (Phase::Real, _) => {
                                all.add(sum);
                                all.add(back);
                            }
                            (_, Some(i)) => {
                                all.add(late(*f, sides[i]).scaled(size));
                                all.add(back.times(turn).times(late(*f, sides[i])));
                            }
                            _ => {
                                together += size;
                                echoes.add(back.times(turn));
                            }
                        }
                        energy += sum.norm_sqr();
                    }
                    let (coherent, all) = (coherence(*f), all.norm_sqr().sqrt() + together + echoes.re);
                    coherent * all * all + coherent * echoes.im * echoes.im + (1.0 - coherent) * energy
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
