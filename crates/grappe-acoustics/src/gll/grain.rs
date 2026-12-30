//! D'une caisse d'un GLL, un `.grain` : ses sources, leurs ballons et ce qu'il faut en dire.

use super::drawing::{to_stl, Drawing};
use super::filter::Filter;
use super::{BoxType, Definition, Gll, Placed};
use crate::air::Atmosphere;
use crate::balloons::balloon::direction;
use crate::balloons::generate::MARK;
use crate::balloons::{Complex, Directivity};
use glam::DVec3;
use grain_format::{assemble, npy, GRAIN_VERSION};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// Sous ce niveau, vu du milieu de la bande, la réponse n'est plus que du bruit de mesure.
const SILENT_DB: f64 = 40.0;
/// Un creux plus profond dans la bande vient de sources qui s'annulent.
const NULL_DB: f64 = 15.0;
/// Un sub ne monte pas plus haut. Sans filtre, le T-SUB de d&b atteint 408 Hz ; une enceinte large
/// bande dépasse toujours plusieurs kHz.
const SUB_BELOW_HZ: f64 = 1000.0;

/// Ce que la caisse dit d'elle-même, pour en faire une fiche.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub is_sub: bool,
    /// Bande à −6 dB du niveau médian, dans l'axe.
    pub band_hz: [f64; 2],
    /// Ouvertures à −6 dB, lues sur le ballon de 1 à 8 kHz, degrés.
    pub coverage_deg: [f64; 2],
}

pub struct Converted {
    pub grain: Vec<u8>,
    pub sheet: Sheet,
}

/// La réponse dans l'axe de toute la caisse.
struct OnAxis {
    band_hz: [f64; 2],
    /// Première et dernière ligne où elle joue.
    lines: [usize; 2],
    /// Le plus grand creux du milieu de la bande, sous le niveau médian, dB.
    deepest_db: f64,
    /// Retard de la source la plus forte, filtre compris : celui du préréglage, commun à la caisse.
    delay_s: f64,
}

impl BoxType {
    /// Largeur, hauteur et profondeur hors tout, m.
    pub fn size_m(&self) -> Option<[f64; 3]> {
        self.corners.map(|[low, high]| (high - low).to_array()).map(|[depth, width, height]| [width, height, depth])
    }

    /// Le centre d'une caisse de cette profondeur, face avant au même endroit : un ballon
    /// peut aller sur une fiche dont les cotes diffèrent un peu.
    fn center(&self, depth_m: Option<f64>) -> DVec3 {
        let Some([low, high]) = self.corners else { return DVec3::ZERO };
        let depth = depth_m.unwrap_or(high.x - low.x);
        ((low + high) / 2.0).with_x(high.x - depth / 2.0)
    }

    /// De combien elle se resserre vers l'arrière, dessus et dessous comptés, degrés.
    pub fn taper_deg(&self) -> f64 {
        self.drawing.as_ref().map_or(0.0, Drawing::taper_deg)
    }

    /// Le jour entre les arrières de deux boîtes droites, m, si la grappe tourne sur l'arrière
    /// et s'ouvre devant. `None` : elle tourne sur l'avant, ou le fichier ne le dit pas.
    pub fn rear_gap_m(&self) -> Option<f64> {
        let [low, high] = self.corners?;
        let next = self.next.filter(|_| !self.enlarged)?;
        let (middle, height) = ((low.x + high.x) / 2.0, high.z - low.z);
        let step = -next.z;
        let rear = height - 2.0 * (high.x - low.x) * (self.taper_deg() / 2.0).to_radians().tan();
        // Elle finit parfois sur un autre côté qu'elle n'a commencé : une boîte de transition.
        (middle > 0.0 && next.x < middle && step > 0.0 && step < 1.5 * height).then_some((step - rear).max(0.0))
    }

    /// Le modèle 3D, un STL en mm dans le même repère que le ballon. `None` : pas de dessin
    /// dont on puisse retrouver les faces.
    pub fn model(&self, depth_m: Option<f64>) -> Option<Vec<u8>> {
        let triangles = self.drawing.as_ref()?.triangles();
        (!triangles.is_empty()).then(|| to_stl(&triangles, self.center(depth_m)))
    }
}

impl Gll {
    fn filter(&self, s: &Placed) -> Option<&Filter> {
        self.filters.get(&s.filter)?.as_ref()
    }

    fn on_axis(&self, one: &BoxType, speed: f64) -> Result<OnAxis, String> {
        if let Some(why) = self.refusal(one) {
            return Err(format!("« {} » : {why}", one.name));
        }
        let all: Vec<_> = one.sources.iter().map(|s| (s, &self.definitions[&s.definition].axis)).collect();
        let hz = &all[0].1.frequencies;
        if all.iter().any(|(_, a)| a.frequencies != *hz) {
            return Err(format!("« {} » : ses sources n'ont pas les mêmes fréquences", one.name));
        }
        // Seule, une source est de toute façon ramenée à plat : son filtre ne sert qu'à sa bande.
        if all.len() > 1 && all.iter().any(|(s, _)| self.filter(s).is_some_and(|f| !f.is_known())) {
            return Err(format!("« {} » : un filtre entre ses sources n'est pas encore pris en charge", one.name));
        }
        let gains: Vec<Vec<Complex>> = all.iter().map(|(s, _)| {
            let filter = self.filter(s);
            hz.iter().map(|f| filter.map_or(Complex::new(1.0, 0.0), |x| x.at(*f))).collect()
        }).collect();
        let loudness = |k: usize| (0..hz.len()).map(|i| (all[k].1.at(i, 0.0) * gains[k][i]).norm()).fold(0.0, f64::max);
        let loudest = (0..all.len()).max_by(|a, b| loudness(*a).total_cmp(&loudness(*b))).expect("au moins une source");
        let delay_s = all[loudest].1.delay_s + self.filter(all[loudest].0).map_or(0.0, |f| f.delay_s);
        // De loin, droit devant. L'écart entre une source tournée et l'axe ne compte pas ici.
        let level = |i: usize| {
            let front = all.iter().zip(&gains).filter(|((s, _), _)| (s.orientation * DVec3::X).x > 0.0);
            let sum: Complex = front.map(|((s, a), g)| a.at(i, delay_s) * g[i] * Complex::from_polar(1.0, TAU * hz[i] / speed * s.position.x)).sum();
            20.0 * sum.norm().max(1e-9).log10()
        };
        let levels: Vec<f64> = (0..hz.len()).map(level).collect();
        let top = levels.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let mut useful: Vec<f64> = levels.iter().copied().filter(|l| *l > top - 20.0).collect();
        useful.sort_unstable_by(f64::total_cmp);
        let middle = useful[useful.len() / 2];
        let above = |floor: f64| {
            let first = levels.iter().position(|l| *l >= floor).unwrap_or(0);
            [first, levels.iter().rposition(|l| *l >= floor).unwrap_or(first)]
        };
        let band = above(middle - 6.0);
        let deepest_db = middle - levels[band[0]..=band[1]].iter().copied().fold(f64::INFINITY, f64::min);
        Ok(OnAxis { band_hz: band.map(|i| hz[i]), deepest_db, lines: above(middle - SILENT_DB), delay_s })
    }

    /// Un sub ? Ne lit pas ses directions.
    pub fn is_sub(&self, one: &BoxType) -> Result<bool, String> {
        Ok(self.on_axis(one, Atmosphere { temperature_c: 20.0, ..Atmosphere::default() }.speed_of_sound())?.band_hz[1] < SUB_BELOW_HZ)
    }

    /// `depth_m` : la profondeur de la fiche qui reçoit le ballon, si ce n'est pas la sienne.
    pub fn convert(&self, one: &BoxType, file: &str, depth_m: Option<f64>) -> Result<Converted, String> {
        let atmosphere = Atmosphere { temperature_c: 20.0, ..Atmosphere::default() };
        let axis = self.on_axis(one, atmosphere.speed_of_sound())?;
        let hz = &self.definitions[&one.sources[0].definition].axis.frequencies[axis.lines[0]..=axis.lines[1]];
        if hz.len() < 2 {
            return Err(format!("« {} » : bande trop étroite", one.name));
        }

        let mut files = vec![("balloons/frequencies.npy".to_string(), npy::write_f64(&[hz.len()], hz))];
        let mut names: BTreeMap<(&str, &str), (String, &Definition)> = BTreeMap::new();
        for s in &one.sources {
            let d = &self.definitions[&s.definition];
            let name = format!("balloons/b{}.npy", names.len() + 1);
            if let std::collections::btree_map::Entry::Vacant(free) = names.entry((&s.definition, &s.filter)) {
                files.push((name.clone(), self.table(d, self.filter(s), &axis).map_err(|e| format!("source « {} » : {e}", s.definition))?));
                free.insert((name, d));
            }
        }
        let center = one.center(depth_m);
        let (mut sources, mut contexts) = (Vec::new(), serde_json::Map::new());
        for (i, s) in one.sources.iter().enumerate() {
            let (id, (balloon, d)) = (format!("s{}", i + 1), &names[&(s.definition.as_str(), s.filter.as_str())]);
            let (position, q, g) = ((s.position - center).to_array(), s.orientation, d.grid);
            sources.push(json!({
                "id": id, "input": "in", "position_m": position, "orientation_wxyz": [q.w, q.x, q.y, q.z],
                "passive": {"kind": "none"}, "limits": null,
                "band_hz": [hz[0] * (1.0 - 1e-9), hz[hz.len() - 1] * (1.0 + 1e-9)],
                "balloons": [{
                    "file": balloon, "context": id, "calibration": "relative", "origin": null,
                    "symmetry": g.symmetry, "frequencies": {"type": "list", "file": "balloons/frequencies.npy"},
                    "grid": {
                        "type": "polar", "polar_start_deg": 0, "polar_step_deg": g.polar_step_deg, "polar_count": g.polars(),
                        "roll_start_deg": g.start_deg, "roll_step_deg": g.step_deg / g.parts() as f64, "roll_count": g.written(),
                    },
                }],
            }));
            // Un GLL prend la phase à la source, pas au centre de la caisse.
            contexts.insert(id, json!({
                "distance_m": null, "far_field": true, "rotation_center_m": position, "temperature_c": atmosphere.temperature_c,
                "humidity_pct": null, "neighbours": [], "muted_drivers": null,
            }));
        }
        let element = json!({
            "grain_version": GRAIN_VERSION, "synthetic": false, "id": "gll", "kind": "loudspeaker", "origin_note": "Centre de la caisse",
            "mechanical": {"mass_kg": one.mass_kg, "dimensions_m": one.size_m().map(|[w, h, d]| [d, w, h])},
            "acoustic": {"inputs": [{"id": "in"}], "sources": sources, "contexts": contexts, MARK: {"notes": self.notes(one, &axis, file)}},
        });
        files.push(("element.json".into(), serde_json::to_vec_pretty(&element).map_err(|e| e.to_string())?));
        let manifest = json!({
            "format": "grain", "grain_version": GRAIN_VERSION, "id": "gll", "name": one.name, "version": "1.0.0",
            "synthetic": false, "data_license": Value::Null, "generator": "Grappe", "files": [],
        });
        let grain = assemble(manifest, &files)?;
        let is_sub = axis.band_hz[1] < SUB_BELOW_HZ;
        let coverage_deg = if is_sub { [360.0; 2] } else { coverage(&Directivity::read(&grain)?) };
        Ok(Converted { grain, sheet: Sheet { is_sub, band_hz: axis.band_hz, coverage_deg } })
    }

    /// Le ballon d'une source, réponse dans l'axe comprise : ses sources se somment comme
    /// dans la vraie caisse.
    fn table(&self, d: &Definition, filter: Option<&Filter>, axis: &OnAxis) -> Result<Vec<u8>, String> {
        let all = self.directions(d)?;
        if all.iter().any(|r| r.frequencies != d.axis.frequencies) {
            return Err("ses directions n'ont pas les mêmes fréquences".into());
        }
        let lines = axis.lines[0]..=axis.lines[1];
        let front: Vec<Complex> = lines.clone().map(|i| {
            d.axis.at(i, axis.delay_s) * filter.map_or(Complex::new(1.0, 0.0), |f| f.at(d.axis.frequencies[i]))
        }).collect();
        let (polars, meridians, parts) = (d.grid.polars(), d.grid.written(), d.grid.parts());
        let along = |polar: usize, meridian: usize| -> Vec<Complex> {
            let row = d.grid.row(polar, meridian % d.grid.count);
            lines.clone().map(|i| row.map_or(Complex::new(0.0, 0.0), |row| all[row].at(i, 0.0))).collect()
        };
        let mut values = Vec::with_capacity(polars * meridians * front.len());
        for (p, m) in (0..polars).flat_map(|p| (0..meridians).map(move |m| (p, m))) {
            let here = along(p, m / parts);
            let line = match m % parts {
                0 => here,
                part => between(&here, &along(p, m / parts + 1), part as f64 / parts as f64),
            };
            values.extend(line.iter().zip(&front).map(|(v, front)| {
                let v = front * v;
                [v.re as f32, v.im as f32]
            }));
        }
        Ok(npy::write_complex(&[polars * meridians, front.len()], &values))
    }

    fn notes(&self, one: &BoxType, axis: &OnAxis, file: &str) -> Vec<String> {
        let name = &one.name;
        let mut out = vec![match one.sources.len() {
            1 => format!("{name} : ballon lu dans {file} ({}).", self.company),
            n => format!("{name} : {n} sources lues dans {file} ({}), sommées avec leur phase.", self.company),
        }];
        out.push(format!(
            "{name} : réponse ramenée à plat dans l'axe, et {} ms de retard du préréglage retirées. Le niveau maximal n'est pas repris.",
            format!("{:.1}", axis.delay_s * 1000.0).replace('.', ","),
        ));
        if let Some(preset) = &one.preset {
            out.push(format!("{name} : préréglage « {preset} », le premier du fichier."));
        }
        if one.sources.iter().any(|s| self.definitions[&s.definition].grid.front_only) {
            out.push(format!("{name} : mesurée encastrée, donc rien ne part derrière. Le mur ou le plafond qui l'entoure est compris dans le ballon."));
        }
        if one.sources.iter().any(|s| self.definitions[&s.definition].grid.two_planes()) {
            out.push(format!("{name} : mesurée dans les plans horizontal et vertical seulement. En biais, le ballon est interpolé entre les deux."));
        }
        if one.sources.len() > 1 && axis.deepest_db > NULL_DB {
            out.push(format!("{name} : dans l'axe, ses sources s'annulent par endroits. Ramener ce creux à plat y exagère les côtés."));
        }
        if one.enlarged {
            out.push(format!("{name} : son dessin est dix fois trop petit dans le GLL, il a été agrandi. Vérifie ses cotes."));
        }
        if one.corners.is_none() {
            out.push(format!("{name} : cotes illisibles dans le GLL. Ses sources sont placées autour du centre de la caisse, à quelques dizaines de centimètres près."));
        }
        out
    }
}

/// Entre un plan et l'autre, un quart de tour plus loin : les décibels et la phase suivent le
/// carré du cosinus, ce qui donne une ellipse à un pavillon. La phase se déroule depuis le
/// grave, où les deux plans diffèrent peu.
fn between(a: &[Complex], b: &[Complex], part: f64) -> Vec<Complex> {
    let weight = (part * std::f64::consts::FRAC_PI_2).sin().powi(2);
    let mut last = 0.0;
    a.iter().zip(b).map(|(a, b)| {
        let turn = (b * a.conj()).arg();
        last = turn + TAU * ((last - turn) / TAU).round();
        let level = a.norm().max(1e-12).powf(1.0 - weight) * b.norm().max(1e-12).powf(weight);
        Complex::from_polar(level, a.arg() + weight * last)
    }).collect()
}

/// Ouvertures horizontale et verticale à −6 dB, moyennes en énergie de 1 à 8 kHz.
fn coverage(balloon: &Directivity) -> [f64; 2] {
    const FAR_M: f64 = 1000.0;
    let speed = Atmosphere::default().speed_of_sound();
    let hz: Vec<f64> = (0..=36).map(|i| 1000.0 * 2f64.powf(f64::from(i) / 12.0)).collect();
    let level = |angle_deg: f64, roll_deg: f64| {
        let point = direction(angle_deg, roll_deg) * FAR_M;
        let energy: f64 = hz.iter().filter_map(|f| balloon.at(*f)?.pressure(point, TAU * f / speed)).map(|p| p.norm_sqr()).sum();
        10.0 * energy.max(1e-30).log10()
    };
    [[0.0, 180.0], [90.0, 270.0]].map(|sides| {
        let front = level(0.0, 0.0);
        sides.map(|roll| {
            let mut before = 0.0;
            for angle in 1..=180 {
                let lost = front - level(f64::from(angle), roll);
                if lost >= 6.0 {
                    return f64::from(angle) - (lost - 6.0) / (lost - before);
                }
                before = lost;
            }
            180.0
        }).iter().sum::<f64>().clamp(5.0, 360.0).round()
    })
}
