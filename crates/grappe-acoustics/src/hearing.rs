//! Ce que les deux oreilles reçoivent, en chiffres : de quoi vérifier une écoute sans
//! l'entendre.
//!
//! - `arrivals` : ce qui arrive en direct en un point, dans l'ordre, avec sa direction ;
//! - `interaural` : l'écart entre les deux oreilles dans une bande.
//!
//! L'auditeur regarde la scène, vers `−x` : sa gauche est vers `−y` (voir `listening`).

use super::autofilter::FilterSet;
use super::field::{BandSelection, Field, Route};
use super::matrix::Channel;
use super::scene::SoundScene;
use super::source::Complex;
use glam::DVec3;
use realfft::RealFftPlanner;
use std::collections::BTreeMap;

/// Écart cherché entre les oreilles, s : celui de l'IACC (ISO 3382-1).
const MAX_ITD_S: f64 = 0.001;

/// Une grappe ou une enceinte posée, vue de l'auditeur.
#[derive(Clone, Debug)]
pub struct Arrival<'a> {
    pub id: &'a str,
    /// Retard de sa première enceinte sur la première arrivée de toutes, s.
    pub delay_s: f64,
    /// Niveau large bande, même référence que les cartes, dB.
    pub level_db: f64,
    /// Azimut positif à gauche de l'auditeur, 0 devant ; élévation positive en haut.
    pub azimuth_deg: f64,
    pub elevation_deg: f64,
    pub sends: [f64; Channel::ALL.len()],
}

/// Tout ce qui joue, de la première arrivée à la dernière.
pub fn arrivals<'a>(scene: &'a SoundScene<'a>, point: DVec3, filters: Option<&'a FilterSet>) -> Result<Vec<Arrival<'a>>, String> {
    struct Seen {
        at_s: f64,
        energy: f64,
        toward: DVec3,
        sends: [f64; Channel::ALL.len()],
    }
    let field = Field::new(scene, filters);
    let mut seen: BTreeMap<&str, Seen> = BTreeMap::new();
    let mut routes = field.routes(point);
    routes.retain(Route::is_direct);
    for (p, at_s) in field.playing().zip(routes.iter().map(|r| r.at_s)) {
        let one = seen.entry(p.system).or_insert(Seen { at_s: f64::INFINITY, energy: 0.0, toward: DVec3::ZERO, sends: p.sends });
        one.at_s = one.at_s.min(at_s);
    }
    let lines = BandSelection::Wide.lines()?;
    for &f in &lines {
        let mut sums: BTreeMap<&str, Complex> = BTreeMap::new();
        field.each_pressure(point, &routes, f, |_, from, p| {
            sums.entry(from.system).or_default().add(p);
            let one = seen.get_mut(from.system).expect("vue plus haut");
            one.toward += (from.source.origin - point).normalize_or_zero() * p.norm_sqr();
        });
        for (id, sum) in sums {
            seen.get_mut(id).expect("vue plus haut").energy += sum.norm_sqr() / lines.len() as f64;
        }
    }
    let first = seen.values().map(|s| s.at_s).fold(f64::INFINITY, f64::min);
    let mut all: Vec<_> = seen
        .into_iter()
        .map(|(id, s)| Arrival {
            id,
            delay_s: s.at_s - first,
            level_db: 10.0 * s.energy.log10(),
            azimuth_deg: (-s.toward.y).atan2(-s.toward.x).to_degrees(),
            elevation_deg: s.toward.z.atan2(s.toward.x.hypot(s.toward.y)).to_degrees(),
            sends: s.sends,
        })
        .collect();
    all.sort_by(|a, b| a.delay_s.total_cmp(&b.delay_s));
    Ok(all)
}

#[derive(Clone, Copy, Debug)]
pub struct Interaural {
    /// Avance de l'oreille gauche, s. Positive : le son vient de la gauche.
    pub itd_s: f64,
    /// Ce que la gauche reçoit de plus, dB.
    pub ild_db: f64,
    /// Ressemblance des deux oreilles, de 0 à 1 : 1, une image nette ; bas, une image large.
    pub iacc: f64,
}

/// Compare les réponses des deux oreilles dans une octave. `None` : rien n'y arrive.
pub fn interaural(ears: &[Vec<f32>; 2], sample_rate_hz: u32, center_hz: f64) -> Option<Interaural> {
    let length = ears[0].len();
    let rate = f64::from(sample_rate_hz);
    let mut planner = RealFftPlanner::<f64>::new();
    let forward = planner.plan_fft_forward(length);
    let [left, right] = [0, 1].map(|ear| {
        let mut time: Vec<f64> = ears[ear].iter().map(|v| f64::from(*v)).collect();
        let mut spectrum = forward.make_output_vec();
        forward.process(&mut time, &mut spectrum).expect("longueurs fixes");
        spectrum
    });
    let mut energy = [0.0; 2];
    let mut cross = forward.make_output_vec();
    let half = std::f64::consts::SQRT_2;
    // Le continu et la dernière raie restent nuls : l'inverse les veut réels.
    for k in 1..length / 2 {
        let f = k as f64 * rate / length as f64;
        if (center_hz / half..center_hz * half).contains(&f) {
            energy[0] += left[k].norm_sqr();
            energy[1] += right[k].norm_sqr();
            cross[k] = left[k].conj() * right[k];
        }
    }
    if energy.contains(&0.0) {
        return None;
    }
    let mut lags = vec![0.0; length];
    planner.plan_fft_inverse(length).process(&mut cross, &mut lags).expect("longueurs fixes");
    let most = (MAX_ITD_S * rate) as i64;
    let at = |lag: i64| lags[lag.rem_euclid(length as i64) as usize];
    let best = (-most..=most).max_by(|a, b| at(*a).abs().total_cmp(&at(*b).abs()))?;
    let [before, peak, after] = [at(best - 1), at(best), at(best + 1)];
    // Sommet de la parabole : un échantillon vaut déjà 21 µs.
    let bend = before - 2.0 * peak + after;
    let shift = if bend == 0.0 { 0.0 } else { (0.5 * (before - after) / bend).clamp(-0.5, 0.5) };
    Some(Interaural {
        itd_s: (best as f64 + shift) / rate,
        ild_db: 10.0 * (energy[0] / energy[1]).log10(),
        // L'inverse n'est pas normalisée, et chaque raie y compte deux fois.
        iacc: (2.0 * peak.abs() / (4.0 * energy[0] * energy[1]).sqrt()).min(1.0),
    })
}
