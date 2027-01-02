//! Du problème à la grille, puis des pressions de la grille à celles qu'on demande.

use crate::dispersion::{Dispersion, COURANT_SQ};
use crate::grid::{self, Grid, Special};
use crate::layer::Layer;
use crate::loss::{self, Pole, POLES};
use crate::{cpu, gpu};
use glam::DVec3;
use num_complex::{Complex, Complex64};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

pub const CANCELLED: &str = "calcul annulé";

/// Mailles par longueur d'onde, à la plus haute fréquence : ce qu'il faut, et mieux si la scène
/// est petite. Un mur y est placé à une demi-maille près.
const CELLS_PER_WAVE: f64 = 7.0;
const FINER: [f64; 3] = [14.0, 11.0, 9.0];
/// Épaisseur des bords ouverts, en longueurs d'onde à la plus haute fréquence. Plus mince, elle
/// renverrait le grave.
const EDGE_WAVES: f64 = 2.3;
/// Durée simulée au plus, s : une salle très réverbérante n'en finirait pas.
const MAX_S: f64 = 4.0;
/// Durée laissée à l'impulsion des enceintes, retards compris, s.
const PULSE_S: f64 = 1.4;
/// Avance laissée à l'impulsion, s.
const LEAD_S: f64 = 0.05;
/// Une lecture tous les deux pas suffit : rien ne joue dans le haut de la grille.
pub const EVERY: usize = 2;
/// Pas calculés entre deux contrôles.
pub const BLOCK: usize = 64;
/// Le calcul s'arrête quand le son est tombé là, rapporté à son plus fort.
const DECAYED: f32 = 0.01;

/// Ce qu'une paroi fait au son.
pub struct Skin<'a> {
    /// Admittance rapportée à l'air, en `e^(+jωt)`, selon la fréquence, Hz.
    pub admittance: Box<dyn Fn(f64) -> Complex64 + Sync + 'a>,
    /// `None` : rien ne passe.
    pub mass_kg_m2: Option<f64>,
}

pub struct Mesh {
    pub triangles: Vec<[DVec3; 3]>,
    /// Son numéro dans `Problem::skins`.
    pub skin: usize,
    /// Plein : l'air n'y entre pas.
    pub solid: bool,
}

pub struct Source<'a> {
    pub name: String,
    pub at: DVec3,
    /// Ce qu'elle joue à une fréquence : la part égale partout, puis celle qui suit x, y et z.
    /// La pression à un mètre, sans la phase du trajet.
    pub plays: Box<dyn Fn(f64) -> [Complex64; 4] + Sync + 'a>,
}

/// Mètres ; le sol est à `z = 0`.
pub struct Problem<'a> {
    pub speed_m_s: f64,
    pub air_density: f64,
    pub skins: Vec<Skin<'a>>,
    /// La paroi du sol. `None` : rien en dessous.
    pub ground: Option<usize>,
    pub meshes: Vec<Mesh>,
    pub sources: Vec<Source<'a>>,
    /// Où la pression sera lue. Rien n'est gardé ailleurs.
    pub points: Vec<DVec3>,
    /// Et partout sur ces surfaces : leurs quatre coins, dans l'ordre du tour.
    pub patches: Vec<[DVec3; 4]>,
    pub lines_hz: Vec<f64>,
    /// Jusqu'où calculer, de la plus haute fréquence à la plus basse : une trop grande scène se
    /// contente des suivantes.
    pub tops_hz: Vec<f64>,
    /// La grille s'affine tant qu'elle tient en ce nombre de points.
    pub fine_nodes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    /// La carte graphique, à défaut le processeur.
    Auto,
    Gpu,
    Cpu,
}

/// Ce que les deux moteurs exécutent.
pub struct Job {
    pub grid: Grid,
    pub specials: Vec<Special>,
    /// Pertes de chaque point près d'une paroi : la constante, puis chaque filtre.
    pub losses: Vec<[f32; POLES + 1]>,
    pub poles: [Pole; POLES],
    pub layer: Layer,
    /// Par rangée de points le long de x : le son n'y arrive jamais.
    pub silent: Vec<bool>,
    pub inject: Vec<u32>,
    /// Par point, à la suite.
    pub signals: Vec<f32>,
    pub signal_steps: usize,
    pub receivers: Vec<u32>,
    /// Radians par pas de chaque fréquence lue.
    pub angles: Vec<f64>,
    pub max_steps: usize,
}

/// Quand s'arrêter.
#[derive(Default)]
pub struct Decay {
    loudest: f32,
    quiet: usize,
}

impl Job {
    /// Quelques points d'écoute, pour savoir si le son est éteint.
    pub fn probes(&self) -> Vec<u32> {
        self.receivers.iter().copied().step_by(self.receivers.len().div_ceil(1024)).collect()
    }
}

impl Decay {
    /// `heard` : la pression aux points de `Job::probes`, après `steps` pas.
    pub fn done(&mut self, heard: &[f32], steps: usize, job: &Job) -> bool {
        let level = (heard.iter().map(|v| v * v).sum::<f32>() / heard.len() as f32).sqrt();
        self.loudest = self.loudest.max(level);
        self.quiet = if level <= DECAYED * self.loudest { self.quiet + 1 } else { 0 };
        steps >= job.max_steps || steps > job.signal_steps && self.loudest > 0.0 && self.quiet >= 3
    }
}

/// Lectures de la grille, par point puis par fréquence, et nombre de pas faits.
pub type Readings = (Vec<Complex<f32>>, usize);

/// La pression calculée autour des points demandés.
pub struct Waves {
    grid: Grid,
    receivers: Vec<u32>,
    lines_hz: Vec<f64>,
    values: Vec<Complex<f32>>,
    /// Qui a calculé.
    pub engine: String,
    pub simulated_s: f64,
    /// Le son résonnait encore à la fin.
    pub cut_short: bool,
    pub step_m: f64,
    pub nodes: usize,
}

impl Waves {
    pub fn lines_hz(&self) -> &[f64] {
        &self.lines_hz
    }

    /// Pression à chaque fréquence de `lines_hz`. `None` : hors de ce qui a été calculé, ou dans
    /// la matière d'un objet.
    pub fn at(&self, point: DVec3) -> Option<Vec<Complex64>> {
        let stencil = self.grid.stencil(point, |n| self.receivers.binary_search(&(n as u32)).is_ok())?;
        let n = self.lines_hz.len();
        let mut out = vec![Complex64::default(); n];
        for (node, weight, _) in stencil {
            let row = self.receivers.binary_search(&node).ok()? * n;
            for (sum, v) in out.iter_mut().zip(&self.values[row..row + n]) {
                *sum += weight * Complex64::new(v.re.into(), v.im.into());
            }
        }
        Some(out)
    }
}

/// Le spectre de l'impulsion : nul en continu, éteint bien avant la limite de la grille.
fn pulse(hz: f64, top_hz: f64) -> Complex64 {
    let rise = Complex64::new(0.0, hz) / Complex64::new(15.0, hz);
    let fall = Complex64::new(1.0, hz / (1.4 * top_hz)).inv();
    let end = ((hz / top_hz - 1.15) / 0.65).clamp(0.0, 1.0);
    rise.powi(2) * fall.powi(4) * (0.5 + 0.5 * (std::f64::consts::PI * end).cos())
}

fn bounds(points: impl Iterator<Item = DVec3>) -> (DVec3, DVec3) {
    points.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), p| (l.min(p), h.max(p)))
}

/// La grille la plus fine qui tienne en `max_nodes` points.
fn plan(problem: &Problem, max_nodes: usize) -> Result<(Job, Dispersion, f64, Vec<f64>), String> {
    let speed = problem.speed_m_s;
    let corners = problem.meshes.iter().flat_map(|m| m.triangles.iter().flatten().copied());
    let (low, high) = bounds(problem.sources.iter().map(|s| s.at).chain(problem.points.iter().copied()).chain(problem.patches.iter().flatten().copied()).chain(corners));
    if !(low.is_finite() && high.is_finite()) {
        return Err("rien à calculer".into());
    }
    let fits = |top: f64, cells: f64, most: usize| {
        let step = speed / (top * cells);
        let (size, origin) = Grid::shape(low - DVec3::ONE, high + DVec3::ONE, step, (cells * EDGE_WAVES) as usize, problem.ground.is_some());
        let nodes = size.iter().map(|n| *n as f64).product::<f64>();
        (nodes <= most as f64).then_some((top, step, (cells * EDGE_WAVES) as usize, size, origin))
    };
    let fine = problem.tops_hz.first().and_then(|top| FINER.iter().find_map(|cells| fits(*top, *cells, problem.fine_nodes.min(max_nodes))));
    let (top, step, edge, size, origin) = fine.or_else(|| problem.tops_hz.iter().find_map(|top| fits(*top, CELLS_PER_WAVE, max_nodes))).ok_or("scène trop étendue pour le calcul d'ondes")?;
    let d = Dispersion::new(step, speed);

    let mut grid = Grid::new(size, origin, step);
    if let Some(skin) = problem.ground {
        grid.add_ground(skin);
    }
    for m in &problem.meshes {
        let through = grid::through(problem.skins[m.skin].mass_kg_m2, problem.air_density, &d);
        grid.add(&m.triangles, m.skin, through, m.solid);
    }
    let specials = grid.specials();
    let fitted: Vec<_> = problem.skins.iter().map(|s| loss::fit(&d, 25.0f64.min(top / 2.0), top, &*s.admittance)).collect();
    let courant = COURANT_SQ.sqrt() as f32;
    let losses = specials
        .iter()
        .map(|s| std::array::from_fn(|i| s.walls.iter().map(|w| courant * w.area * fitted[w.skin][i]).sum()))
        .collect();
    let mut layer = Layer::new(size, edge, problem.ground.is_some(), &d, speed);

    let (inject, signals, signal_steps) = signals(problem, &grid, &d, top)?;
    // Dehors, autour d'une salle fermée, il ne se passe rien.
    let reached = grid.reached(&inject);
    layer.nodes.retain(|n| reached[*n as usize]);
    let silent = reached.chunks(size[0]).map(|row| !row.contains(&true)).collect();
    let mut read = vec![false; reached.len()];
    let mut mark = |p: DVec3| grid.around(p).for_each(|n| read[n as usize] = true);
    problem.points.iter().for_each(|p| mark(*p));
    for [a, b, c, d] in &problem.patches {
        let count = |from: f64, to: f64| (2.0 * from.max(to) / step).ceil().max(1.0) as usize;
        let (across, along) = (count((*b - *a).length(), (*c - *d).length()), count((*d - *a).length(), (*c - *b).length()));
        for i in 0..=along {
            let v = i as f64 / along as f64;
            let (left, right) = (a.lerp(*d, v), b.lerp(*c, v));
            (0..=across).for_each(|j| mark(left.lerp(right, j as f64 / across as f64)));
        }
    }
    let receivers: Vec<u32> = (0..read.len() as u32).filter(|n| read[*n as usize]).collect();
    if receivers.is_empty() {
        return Err("aucun point d'écoute à calculer".into());
    }
    let lines: Vec<f64> = problem.lines_hz.iter().copied().filter(|f| *f <= top * 1.001).collect();
    let angles = lines.iter().map(|f| d.angle(*f)).collect();
    let max_steps = (MAX_S / d.dt_s) as usize / BLOCK * BLOCK;
    let job = Job { grid, specials, losses, poles: loss::poles(&d), layer, silent, inject, signals, signal_steps, receivers, angles, max_steps };
    Ok((job, d, top, lines))
}

/// Ce que chaque point de la grille reçoit des enceintes, pas à pas.
fn signals(problem: &Problem, grid: &Grid, d: &Dispersion, top: f64) -> Result<(Vec<u32>, Vec<f32>, usize), String> {
    let mut planner = realfft::RealFftPlanner::<f64>::new();
    let pulse_steps = ((PULSE_S / d.dt_s) as usize).next_power_of_two();
    let inverse = planner.plan_fft_inverse(pulse_steps);
    let lead = (LEAD_S / d.dt_s).round();
    let bins: Vec<Option<(f64, Complex64)>> = (0..=pulse_steps / 2)
        .map(|b| {
            let angle = TAU * b as f64 / pulse_steps as f64;
            let hz = d.frequency(angle).filter(|hz| *hz > 0.0)?;
            let shape = pulse(hz, top);
            (shape.norm() > 1e-7).then(|| (hz, shape * Complex64::from_polar(1.0, -angle * lead)))
        })
        .collect();
    let scale = 2.0 * TAU * COURANT_SQ / d.step_m / pulse_steps as f64;
    let mut inject: BTreeMap<u32, Vec<f64>> = BTreeMap::new();
    for source in &problem.sources {
        let stencil = grid.stencil(source.at, |_| true).ok_or_else(|| format!("« {} » est à l'intérieur d'un objet plein", source.name))?;
        let spectra: Vec<_> = bins.iter().map(|b| b.map_or([Complex64::default(); 4], |(hz, shape)| (source.plays)(hz).map(|v| v * shape))).collect();
        let played: [Vec<f64>; 4] = std::array::from_fn(|c| {
            let mut spectrum: Vec<Complex64> = spectra
                .iter()
                .zip(&bins)
                .map(|(s, b)| match (c, b) {
                    (0, _) => s[0],
                    // Une source qui suit un axe est la pente d'une source ronde.
                    (_, Some((hz, _))) => s[c] / Complex64::new(0.0, TAU * hz / problem.speed_m_s),
                    _ => Complex64::default(),
                })
                .collect();
            spectrum[pulse_steps / 2].im = 0.0;
            let mut out = inverse.make_output_vec();
            inverse.process(&mut spectrum, &mut out).expect("tailles fixes");
            out
        });
        for (node, weight, slope) in stencil {
            let signal = inject.entry(node).or_insert_with(|| vec![0.0; pulse_steps]);
            for (i, v) in signal.iter_mut().enumerate() {
                *v += scale * (weight * played[0][i] + slope.x * played[1][i] + slope.y * played[2][i] + slope.z * played[3][i]);
            }
        }
    }
    let loudest = inject.values().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
    if loudest == 0.0 {
        return Err("rien ne joue dans le grave".into());
    }
    let last = |s: &Vec<f64>| s.iter().rposition(|v| v.abs() > 3e-4 * loudest).map_or(0, |i| i + 1);
    let steps = inject.values().map(last).max().unwrap_or(1).max(1);
    let all = inject.values().flat_map(|s| s[..steps].iter().map(|v| *v as f32)).collect();
    Ok((inject.into_keys().collect(), all, steps))
}

/// Calcule. `goes_on` est consulté souvent : à `false`, le calcul s'arrête avec `CANCELLED`.
pub fn solve(problem: &Problem, engine: Engine, goes_on: &(dyn Fn() -> bool + Sync)) -> Result<Waves, String> {
    let card = if engine == Engine::Cpu { Err(String::new()) } else { gpu::card() };
    if let (Engine::Gpu, Err(e)) = (engine, &card) {
        return Err(e.clone());
    }
    if let Ok(card) = &card {
        let (job, d, top, lines) = plan(problem, card.max_nodes())?;
        match card.run(&job, goes_on) {
            Ok(read) => return Ok(finish(job, d, top, lines, read, card.name())),
            Err(e) if e == CANCELLED || engine == Engine::Gpu => return Err(e),
            // Mémoire pleine ou pilote perdu : le processeur reprend.
            Err(_) => {}
        }
    }
    let (job, d, top, lines) = plan(problem, cpu::MAX_NODES)?;
    let read = cpu::run(&job, goes_on)?;
    Ok(finish(job, d, top, lines, read, "processeur".into()))
}

fn finish(job: Job, d: Dispersion, top: f64, lines_hz: Vec<f64>, (mut values, steps): Readings, engine: String) -> Waves {
    let lead = (LEAD_S / d.dt_s).round();
    let fix: Vec<Complex<f32>> = lines_hz
        .iter()
        .map(|f| {
            let played = pulse(*f, top) * Complex64::from_polar(1.0, -d.angle(*f) * lead) * d.excess(*f);
            let v = EVERY as f64 / played;
            Complex::new(v.re as f32, v.im as f32)
        })
        .collect();
    for row in values.chunks_mut(lines_hz.len()) {
        row.iter_mut().zip(&fix).for_each(|(v, k)| *v *= k);
    }
    Waves {
        nodes: job.grid.size.iter().product(),
        cut_short: steps >= job.max_steps,
        simulated_s: steps as f64 * d.dt_s,
        step_m: d.step_m,
        grid: job.grid,
        receivers: job.receivers,
        lines_hz,
        values,
        engine,
    }
}
