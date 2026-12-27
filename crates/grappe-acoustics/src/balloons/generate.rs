//! Fabriquer le ballon d'une enceinte : sa forme (omni, ouvertures ou guide), ce que ses
//! relevés en corrigent, et sa réponse dans l'axe si elle est mesurée.
//!
//! Le résultat est un `.grain` ordinaire, dans la convention des cartes : une pression
//! relative, où 1 est un front plan dans l'axe à 1 m. Un front courbé y garde donc ce qu'il
//! perd dans l'aigu, et la bande de l'enceinte y est. `MARK` le dit à la lecture.
//!
//! **Un guide est haut.** Vu de près, un seul ballon serait faux : 9,5 dB à 3 m et 10 kHz
//! pour huit boîtes de 485 mm. Il est donc découpé en tranches de 6 cm, chacune avec son
//! ballon ; leur somme rend le guide à toute distance d'écoute.

use super::balloon::Grid;
use super::{Atmosphere, Complex};
use crate::low::Low;
use crate::measured::Measured;
use crate::model::Model;
use crate::source::{band_response, crossover, Mouth, Pattern};
use glam::DVec3;
use grappe_loudspeaker::AxisCurve;
use grain_format::{assemble, npy, GRAIN_VERSION};
use serde_json::{json, Value};
use std::f64::consts::TAU;

/// Où un `.grain` fabriqué dit comment le lire, dans `acoustic`.
pub(crate) const MARK: &str = "x_grappe";
pub(super) const LEVEL: &str = "map";

/// Hauteur visée d'une tranche de guide, m.
const SLICE_M: f64 = 0.062;
const MOST_SLICES: usize = 32;
/// Pas de la grille, degrés.
const STEP_DEG: f64 = 5.0;
/// Lignes par octave autour de 1 kHz : 19,7 Hz à 20,2 kHz, comme la table de lecture.
const PER_OCTAVE: i32 = 24;
const LINES: std::ops::RangeInclusive<i32> = -136..=104;
/// Deux octaves après le raccord, une voie est à −48 dB : elle se tait.
const WAY_REACH: f64 = 4.0;

/// La réponse complexe dans l'axe, délai de propagation retiré. Seule sa forme sert : elle
/// est ramenée à 0 dB en moyenne.
#[derive(Clone, Debug)]
pub struct AxisResponse {
    frequencies: Vec<f64>,
    values: Vec<Complex>,
    has_phase: bool,
}

/// Distance qui vaut l'infini pour une enceinte, m.
const FAR_M: f64 = 1000.0;

impl AxisResponse {
    /// D'après un relevé. De près, un guide haut ne sonne pas comme de loin : le modèle de la
    /// fiche fait passer du micro à l'infini. Sans phase mesurée, celle de la fiche sert.
    pub fn measured(curve: &AxisCurve, far_field: bool, pattern: Pattern, band_hz: Option<[f64; 2]>) -> Result<Self, String> {
        let speed = Atmosphere { temperature_c: 20.0, ..Atmosphere::default() }.speed_of_sound();
        let on_axis = |band_hz, f: f64, distance: f64| {
            let p = Model::new(pattern, band_hz, f, speed).pressure(DVec3::X * distance);
            Complex::new(p.re, p.im) * Complex::from_polar(distance, TAU * f / speed * distance)
        };
        let value = |(i, f): (usize, &f64)| {
            let level = 10f64.powf(curve.levels_db[i] / 20.0);
            let away = if far_field { Complex::ONE } else { on_axis(None, *f, FAR_M) / on_axis(None, *f, curve.distance_m) };
            match &curve.phases_deg {
                Some(phases) => Complex::from_polar(level, phases[i].to_radians()) * away,
                None => Complex::from_polar(level * away.norm(), on_axis(band_hz, *f, FAR_M).arg()),
            }
        };
        let values = curve.frequencies_hz.iter().enumerate().map(value).collect();
        Ok(Self { has_phase: curve.phases_deg.is_some(), ..Self::new(curve.frequencies_hz.clone(), values, band_hz)? })
    }

    /// `useful_hz` : la bande dont la moyenne vaut 0 dB. `None` : toute la mesure.
    pub fn new(frequencies: Vec<f64>, values: Vec<Complex>, useful_hz: Option<[f64; 2]>) -> Result<Self, String> {
        let ordered = frequencies.len() >= 2 && frequencies[0] > 0.0 && frequencies.windows(2).all(|w| w[0] < w[1]);
        let sound = values.iter().all(|v| v.is_finite() && v.norm() > 0.0);
        if !ordered || !sound || frequencies.len() != values.len() || !frequencies.iter().all(|f| f.is_finite()) {
            return Err("réponse dans l'axe : fréquences croissantes et niveaux finis attendus".into());
        }
        let [low, high] = useful_hz.unwrap_or([0.0, f64::INFINITY]);
        let lines: Vec<f64> = frequency_lines().filter(|f| (low..=high).contains(f) && covers(&frequencies, *f)).collect();
        if lines.is_empty() {
            return Err("réponse dans l'axe : elle ne couvre pas la bande de l'enceinte".into());
        }
        let mean = lines.iter().map(|f| super::balloon::at_frequency(&frequencies, &values, *f).norm().ln()).sum::<f64>();
        let level = (mean / lines.len() as f64).exp();
        Ok(Self { values: values.into_iter().map(|v| v / level).collect(), frequencies, has_phase: true })
    }

    /// Hors de la mesure, `sheet`, la réponse de la fiche, la prolonge depuis son bord : un
    /// ballon fabriqué doit tout couvrir.
    fn at(&self, f: f64, sheet: impl Fn(f64) -> Complex) -> Complex {
        let known = |f| super::balloon::at_frequency(&self.frequencies, &self.values, f);
        let edge = f.clamp(self.frequencies[0], self.frequencies[self.frequencies.len() - 1]);
        if edge == f { known(f) } else { known(edge) * sheet(f) / sheet(edge) }
    }
}

fn covers(frequencies: &[f64], f: f64) -> bool {
    f >= frequencies[0] && f <= frequencies[frequencies.len() - 1]
}

fn frequency_lines() -> impl Iterator<Item = f64> {
    LINES.map(|k| 1000.0 * 2f64.powf(f64::from(k) / f64::from(PER_OCTAVE)))
}

/// De quoi fabriquer un ballon.
#[derive(Clone, Copy, Debug)]
pub struct Recipe<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub pattern: Pattern,
    pub band_hz: Option<[f64; 2]>,
    /// Centre de la face avant, vu du centre de la caisse, m.
    pub front: DVec3,
    /// Coupes ou sphère relevées, qui corrigent la forme.
    pub measured: Option<&'a Measured>,
    /// Le grave d'une enceinte à guide, relevé à part. Sinon, supposé omnidirectionnel.
    pub low: Option<&'a Low>,
    /// Remplace la bande supposée.
    pub axis: Option<&'a AxisResponse>,
    /// Un des relevés est simulé : le ballon ne décrit aucun matériel.
    pub synthetic: bool,
}

/// Une source à écrire : sa place, ce qu'elle rayonne en champ lointain, et où elle joue.
struct Part {
    id: String,
    position: DVec3,
    height_m: f64,
    /// Points rayonnants, vus de `position`. Un seul au centre : une source ponctuelle.
    points: Vec<DVec3>,
    /// Recul de `position` derrière la face avant, m.
    back_m: f64,
    way: Way,
    share: f64,
    plays_hz: [f64; 2],
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// Guide ou cône : la loi de la fiche s'y applique.
    Aimed,
    /// Haut-parleurs de grave d'une enceinte à guide.
    Low,
}

impl Recipe<'_> {
    fn mouth(&self) -> Option<Mouth> {
        if let Pattern::Guide(mouth) = self.pattern { Some(mouth) } else { None }
    }

    fn crossover_hz(&self) -> Option<f64> {
        self.mouth()?.omni_below_hz
    }

    fn parts(&self) -> Vec<Part> {
        let everywhere = [1.0, 100_000.0];
        let point = |id: &str, way, plays_hz| Part {
            id: id.into(), position: self.front, height_m: 0.05, points: vec![DVec3::ZERO], back_m: 0.0, way, share: 1.0, plays_hz,
        };
        let Some(mouth) = self.mouth() else { return vec![point("source", Way::Aimed, everywhere)] };
        let n = ((mouth.height_m / SLICE_M).ceil() as usize).clamp(1, MOST_SLICES);
        let height_m = mouth.height_m / n as f64;
        let place = |s: f64| {
            let (along, back) = mouth.point(s);
            DVec3::new(-back, 0.0, along)
        };
        // Un point tous les 0,2 λ à la plus haute fréquence.
        let grains = (height_m / 0.0034).ceil() as usize;
        let from = mouth.omni_below_hz.map_or(everywhere[0], |f| f / WAY_REACH);
        let mut out: Vec<Part> = (0..n).map(|i| {
            let start = (i as f64 / n as f64 - 0.5) * mouth.height_m;
            let all: Vec<DVec3> = (0..grains).map(|j| place(start + (j as f64 + 0.5) / grains as f64 * height_m)).collect();
            let middle = all.iter().sum::<DVec3>() / grains as f64;
            Part {
                id: format!("guide-{}", i + 1),
                position: self.front + middle,
                height_m,
                points: all.into_iter().map(|p| p - middle).collect(),
                back_m: -middle.x,
                way: Way::Aimed,
                share: 1.0 / n as f64,
                plays_hz: [from, everywhere[1]],
            }
        }).collect();
        if let Some(f) = mouth.omni_below_hz {
            out.push(point("grave", Way::Low, [everywhere[0], f * WAY_REACH]));
        }
        out
    }

    /// Ce que reçoit une voie, bande et raccord compris.
    fn drive(&self, way: Way, f: f64, parts: &[Part], speed: f64) -> Complex {
        let plain = |c: crate::source::Complex| Complex::new(c.re, c.im);
        let ways = |f: f64| match self.crossover_hz() {
            Some(at) => crossover(at, f).map(plain),
            None => [Complex::ZERO, Complex::ONE],
        };
        let band = |f: f64| self.band_hz.map_or(Complex::ONE, |b| plain(band_response(b, f)));
        // Ce que donne dans l'axe, de loin, la somme de toutes les sources.
        let sum = |f: f64| {
            let k = TAU * f / speed;
            let aimed = parts.iter().filter(|p| p.way == Way::Aimed);
            let guide: Complex = aimed.map(|p| p.far(DVec3::X, k) * Complex::from_polar(1.0, k * (p.position - self.front).x)).sum();
            let [low, high] = ways(f);
            low + high * guide
        };
        let [low, high] = ways(f);
        let whole = match self.axis {
            Some(axis) => axis.at(f, |f| band(f) * sum(f)) / sum(f),
            None => band(f),
        };
        whole * if way == Way::Low { low } else { high }
    }

    /// Le `.grain`, prêt à écrire.
    pub fn grain(&self) -> Result<Vec<u8>, String> {
        let atmosphere = Atmosphere { temperature_c: 20.0, ..Atmosphere::default() };
        let speed = atmosphere.speed_of_sound();
        let parts = self.parts();
        let lines: Vec<f64> = frequency_lines().collect();

        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        let mut sources: Vec<Value> = Vec::new();
        let mut written: Vec<(&Part, Table)> = Vec::new();
        for part in &parts {
            // Un ballon à grille fine se contente d'une ligne sur deux : il pèse deux fois moins.
            let every = if self.is_round(part) { 1 } else { 2 };
            let kept = lines.iter().enumerate().filter(|(i, _)| i % every == 0 || i + 1 == lines.len()).map(|(_, f)| *f);
            let hz: Vec<f64> = kept.filter(|f| (part.plays_hz[0]..=part.plays_hz[1]).contains(f)).collect();
            if hz.len() < 2 {
                continue;
            }
            let table = self.table(part, &hz, &parts, speed);
            // Le bas d'un guide est souvent l'image du haut : un demi-tour autour de l'axe
            // le rend, et le fichier est deux fois plus léger.
            let twin = written.iter().find(|(p, t)| {
                p.way == part.way && t.symmetry != "none" && table.symmetry == t.symmetry
                    && (p.position * DVec3::new(1.0, 1.0, -1.0)).distance(part.position) < 1e-9 && t.is_mirror_of(&table)
            });
            let of = twin.map_or(&part.id, |(p, _)| &p.id);
            let (file, axis) = (format!("balloons/{of}.npy"), format!("balloons/{of}-frequencies.npy"));
            if twin.is_none() {
                files.push((file.clone(), npy::write_complex(&[table.values.len() / hz.len(), hz.len()], &table.values)));
                files.push((axis.clone(), npy::write_f64(&[hz.len()], &hz)));
            }
            let turned = twin.is_some();
            let g = table.grid;
            sources.push(json!({
                "id": part.id, "input": "in", "position_m": part.position.to_array(),
                "orientation_wxyz": if turned { [0, 1, 0, 0] } else { [1, 0, 0, 0] },
                "passive": {"kind": "none"}, "limits": null,
                "radiating_height_m": part.height_m, "radiating_width_m": part.height_m,
                "band_hz": [hz[0] * (1.0 - 1e-9), hz[hz.len() - 1] * (1.0 + 1e-9)],
                "balloons": [{
                    "file": file, "context": "calcul", "calibration": "relative", "origin": "simulated",
                    "symmetry": table.symmetry, "frequencies": {"type": "list", "file": axis},
                    "grid": {
                        "type": "polar", "polar_start_deg": g.polar_start, "polar_step_deg": g.polar_step, "polar_count": g.polar_count,
                        "roll_start_deg": g.roll_start, "roll_step_deg": g.roll_step, "roll_count": g.roll_count,
                    },
                }],
            }));
            written.push((part, table));
        }

        let id: String = self.id.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '-' }).collect();
        let element = json!({
            "grain_version": GRAIN_VERSION, "synthetic": self.synthetic, "id": id, "kind": "loudspeaker", "origin_note": "Centre de la caisse",
            "acoustic": {
                "inputs": [{"id": "in"}], "sources": sources,
                "contexts": {"calcul": {
                    "distance_m": null, "far_field": true, "rotation_center_m": [0, 0, 0], "temperature_c": atmosphere.temperature_c,
                    "humidity_pct": null, "neighbours": [], "muted_drivers": null,
                }},
                MARK: {"level": LEVEL, "notes": self.notes()},
            },
        });
        files.push(("element.json".into(), serde_json::to_vec_pretty(&element).map_err(|e| e.to_string())?));
        let manifest = json!({
            "format": "grain", "grain_version": GRAIN_VERSION, "id": id, "name": self.name, "version": "1.0.0",
            "synthetic": self.synthetic, "data_license": null, "generator": "Grappe", "files": [],
        });
        assemble(manifest, &files)
    }

    /// La source rayonne pareil partout : quelques directions suffisent.
    fn is_round(&self, part: &Part) -> bool {
        match part.way {
            Way::Low => self.low.is_none() && self.measured.is_none(),
            Way::Aimed => self.pattern == Pattern::Omni && self.measured.is_none(),
        }
    }

    /// Les valeurs d'une source, réduites à ce que ses symétries ne donnent pas.
    fn table(&self, part: &Part, hz: &[f64], parts: &[Part], speed: f64) -> Table {
        let round = self.is_round(part);
        let grid = if round { Grid { roll_count: 1, ..Grid::full(30.0) } } else { Grid::full(STEP_DEG) };
        // Par fréquence, puis par direction : un relevé se prépare une fois par fréquence.
        let low = self.low.filter(|_| part.way == Way::Low).map(|l| l.toward(&grid.directions().collect::<Vec<_>>(), hz));
        let columns: Vec<Vec<Complex>> = hz.iter().enumerate().map(|(i, &f)| {
            let k = TAU * f / speed;
            let drive = self.drive(part.way, f, parts, speed);
            if let Some(low) = &low {
                return low[i].iter().map(|v| drive * v).collect();
            }
            let correction = self.measured.and_then(|m| m.at(f));
            grid.directions().map(|d| {
                let law = if part.way == Way::Low { 0.0 } else { self.pattern.attenuation_db(d, f) };
                let level_db = correction.map_or(0.0, |c| c.db(d)) - law;
                drive * part.far(d, k) * 10f64.powf(level_db / 20.0)
            }).collect()
        }).collect();
        let whole = Whole { grid, columns };
        let (symmetry, grid) = whole.reduce(round);
        // L'origine des phases est le centre de la caisse.
        let values = grid.directions().zip(whole.rows(&grid)).flat_map(|(d, row)| {
            let along = d.dot(part.position);
            whole.columns.iter().zip(hz).map(move |(column, f)| {
                let v = column[row] * Complex::from_polar(1.0, TAU * f / speed * along);
                [v.re as f32, v.im as f32]
            })
        }).collect();
        Table { grid, symmetry, values, referred: whole }
    }

    /// Ce qui est mesuré, et ce qui est supposé.
    fn notes(&self) -> Vec<String> {
        let name = self.name;
        let mut out = Vec::new();
        if self.synthetic {
            out.push(format!("{name} : au moins un relevé vient de l'enceinte simulée. Ce ballon ne décrit pas le vrai matériel."));
        }
        match self.pattern {
            Pattern::Guide(m) => {
                let slices = self.parts().iter().filter(|p| p.way == Way::Aimed).count();
                out.push(format!("{name} : guide de {:.0} mm calculé d'après la fiche, en {slices} tranches.", m.height_m * 1000.0));
                if let Some(low) = self.low {
                    out.push(low.describe(name));
                } else if let Some(f) = m.omni_below_hz {
                    out.push(format!("{name} : haut-parleurs de grave supposés omnidirectionnels sous {f:.0} Hz."));
                }
            }
            Pattern::Cone { half_horizontal_deg: h, half_vertical_deg: v } =>
                out.push(format!("{name} : ouvertures de la fiche, {:.0}° sur {:.0}°. La forme entre elles est supposée.", 2.0 * h, 2.0 * v)),
            Pattern::Omni => out.push(format!("{name} : supposé omnidirectionnel.")),
        }
        out.extend(self.measured.iter().flat_map(|m| m.describe(name)));
        if self.mouth().is_some() && !self.measured.is_some_and(Measured::has_horizontal) {
            out.push(format!("{name} : directivité horizontale supposée d'après l'ouverture de la fiche. Les niveaux hors axe et à l'arrière sont indicatifs."));
        }
        out.push(match (self.axis, self.band_hz) {
            (Some(a), _) => {
                let hz = &a.frequencies;
                let phase = if a.has_phase { "phase comprise" } else { "phase d'après la fiche" };
                format!("{name} : réponse dans l'axe mesurée de {:.0} à {:.0} Hz, {phase}. Hors de là, bande de la fiche.", hz[0], hz[hz.len() - 1])
            }
            (None, Some(_)) => format!("{name} : réponse supposée plate dans l'axe, bande et phase d'après la fiche."),
            (None, None) => format!("{name} : réponse supposée plate dans l'axe, sans limite de bande."),
        });
        out
    }
}

impl Part {
    /// Champ lointain de la source vue de sa position, sans loi ni filtre. Le recul du front
    /// vaut dans tous les azimuts (`Mouth::point`) ; la place des points ne le donne que devant.
    fn far(&self, d: DVec3, k: f64) -> Complex {
        let turned = d.x.hypot(d.y) - d.x;
        let path = |p: &DVec3| d.dot(*p) - (self.back_m - p.x) * turned;
        let sum: Complex = self.points.iter().map(|p| Complex::from_polar(1.0, k * path(p))).sum();
        sum * self.share / self.points.len() as f64
    }
}

/// Une grille complète, `columns[fréquence][direction]`, phase prise à la source.
struct Whole {
    grid: Grid,
    columns: Vec<Vec<Complex>>,
}

struct Table {
    grid: Grid,
    symmetry: &'static str,
    values: Vec<[f32; 2]>,
    referred: Whole,
}

/// Sous cet écart, deux directions sont pareilles.
const SAME: f64 = 1e-6;

impl Whole {
    /// Ligne de l'image d'une direction, son roulis changé.
    fn image(&self, row: usize, roll: impl Fn(usize) -> usize) -> usize {
        let n = self.grid.roll_count;
        row / n * n + roll(row % n) % n
    }

    fn unchanged_by(&self, other: &Whole, roll: impl Fn(usize) -> usize + Copy) -> bool {
        self.columns.iter().zip(&other.columns).all(|(a, b)| (0..a.len()).all(|r| (a[r] - b[self.image(r, roll)]).norm() < SAME))
    }

    /// La symétrie du ballon, et la part de la grille qui suffit.
    fn reduce(&self, round: bool) -> (&'static str, Grid) {
        let (g, n) = (self.grid, self.grid.roll_count);
        if round {
            return ("axial", g);
        }
        let sides = self.unchanged_by(self, |r| n + n / 2 - r);
        let heights = self.unchanged_by(self, |r| n - r);
        match (sides, heights) {
            (true, true) => ("quarter", Grid { roll_count: n / 4 + 1, ..g }),
            // De la verticale haute à la verticale basse, par la droite : sans passer par 360°.
            (true, false) => ("left_right", Grid { roll_start: 90.0, roll_count: n / 2 + 1, ..g }),
            _ => ("none", g),
        }
    }

    /// Lignes de la grille complète que garde `kept`.
    fn rows(&self, kept: &Grid) -> impl Iterator<Item = usize> {
        let n = self.grid.roll_count;
        let start = (kept.roll_start / kept.roll_step).round() as usize;
        let (polars, rolls) = (kept.polar_count, kept.roll_count);
        (0..polars).flat_map(move |p| (0..rolls).map(move |r| p * n + (start + r) % n))
    }
}

impl Table {
    /// L'autre est-elle la même, haut et bas échangés ?
    fn is_mirror_of(&self, other: &Table) -> bool {
        let (a, b) = (&self.referred, &other.referred);
        let n = a.grid.roll_count;
        a.grid == b.grid && a.columns.len() == b.columns.len() && a.unchanged_by(b, |r| n - r)
    }
}
