//! Écouter un point de la salle : les réponses impulsionnelles qui, appliquées à un
//! morceau, donnent ce qu'on y entend, canal par canal, à gauche et à droite.
//!
//! C'est le modèle des cartes, fréquence par fréquence, avec deux différences. Tout se
//! somme en complexe, grappes comprises : le peigne entre la gauche et la droite,
//! illisible sur une carte, s'entend. Et les retards entre sources sont gardés. En phase
//! idéale (`scene::Phase`), elles arrivent ensemble à l'auditeur, ou chaque côté à son heure.
//!
//! Chaque source reçoit les canaux du programme selon son matriçage (`matrix`). Comme
//! ailleurs : champ direct et premières réflexions, chacune venant de sa propre direction,
//! enceintes supposées plates, gains de filtres et de bande à phase nulle.
//!
//! **Sorties.** Le casque et les haut-parleurs ne demandent pas le même calcul : voir
//! `output`. On regarde vers la scène : la gauche est du côté `−y`, donc la « Gauche » de
//! Grappe, vue de la scène, s'entend à droite.
//!
//! **Niveau.** Une écoute à la moyenne du public sort au niveau du morceau. D'une place
//! à l'autre, la différence de niveau est donc la vraie.

use super::autofilter::FilterSet;
use super::field::{BandSelection, Field, Route};
use super::matrix::Channel;
use super::output::{Output, Pair};
use super::predict::predict;
use super::scene::SoundScene;
use glam::DVec3;
use realfft::num_complex::Complex as Bin;
use realfft::RealFftPlanner;
use std::f64::consts::{PI, TAU};

/// Silence gardé avant la première arrivée, s : un gain à phase nulle déborde un peu avant.
pub const LEAD_S: f64 = 0.08;
/// Place gardée après la dernière arrivée, s.
const TAIL_S: f64 = 0.2;
/// Au-delà, le calcul serait long, et l'écho n'a plus de sens.
const MAX_SPREAD_S: f64 = 2.0;
/// Une fiche peut ne pas dire où s'arrête son grave : un passe-haut doux évite le continu.
const LOW_CUT_HZ: f64 = 12.0;
/// Fondu de l'extrême aigu.
const HIGH_FADE_HZ: [f64; 2] = [20_000.0, 22_000.0];
/// Grille du niveau moyen du public : une moyenne se contente d'un pas large.
const REFERENCE_SPACING_M: f64 = 2.0;

/// Ce que devient un canal du programme jusqu'aux deux sorties.
#[derive(Clone, Debug)]
pub struct Heard {
    pub channel: Channel,
    /// Réponses impulsionnelles de la sortie gauche puis de la droite, déjà ramenées à
    /// la moyenne du public.
    pub ears: [Vec<f32>; 2],
}

#[derive(Clone, Debug)]
pub struct Listening {
    pub sample_rate_hz: u32,
    /// Un élément par canal, dans l'ordre des voies du morceau.
    pub channels: Vec<Heard>,
    /// Instant de la première arrivée au centre de la tête dans les réponses, s.
    pub lead_s: f64,
    /// Niveau large bande par rapport à la moyenne du public, dB, comme sur la carte.
    /// Sans public, le point est sa propre référence.
    pub relative_db: f64,
}

/// Correction des deux bouts du spectre.
fn edges(f: f64) -> f64 {
    let low = f * f / (f * f + LOW_CUT_HZ * LOW_CUT_HZ);
    let [from, to] = HIGH_FADE_HZ;
    low * (0.5 + 0.5 * (PI * ((f - from) / (to - from)).clamp(0.0, 1.0)).cos())
}

/// Ce que reçoivent les deux sorties, en bruit rose et sans interférence entre enceintes : un
/// peigne changerait d'une tête à l'autre sans que le niveau perçu ne change.
fn energy(field: &Field, point: DVec3, routes: &[Route], pairs: &[Pair]) -> Result<f64, String> {
    let mut sum = 0.0;
    for f in BandSelection::Wide.lines()? {
        let mut each = pairs.iter();
        field.each_pressure(point, routes, f, |_, _, p| {
            let [left, right] = each.next().expect("une paire par trajet").gains(f);
            sum += p.norm_sqr() * (left.norm_sqr() + right.norm_sqr());
        });
    }
    Ok(sum)
}

pub fn listen(
    scene: &SoundScene,
    point: DVec3,
    output: Output,
    filters: Option<&FilterSet>,
    sample_rate_hz: u32,
) -> Result<Listening, String> {
    if !(44_100..=192_000).contains(&sample_rate_hz) {
        return Err(format!("fréquence d'échantillonnage hors domaine : {sample_rate_hz} Hz"));
    }
    let reference = predict(scene, BandSelection::Wide, REFERENCE_SPACING_M, None, filters)?.reference_db;
    let field = Field::new(scene, filters);
    if field.is_silent() {
        return Err("aucune enceinte active".into());
    }
    let here = field.levels_db(&[point], &BandSelection::Wide.lines()?)[0];
    let reference = reference.unwrap_or(here);

    let routes = field.routes(point);
    let [first, last] = routes.iter().map(|r| r.at_s).fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], t| [a.min(t), b.max(t)]);
    if last - first > MAX_SPREAD_S {
        return Err(format!("les sources arrivent ici sur {:.1} s : c'est trop étalé pour l'écouter", last - first));
    }
    let rate = f64::from(sample_rate_hz);
    let length = (((LEAD_S + last - first + TAIL_S) * rate) as usize).next_power_of_two();
    let gain = 10f64.powf(-reference / 20.0) / length as f64;
    let shift = first - LEAD_S;
    let speed = scene.atmosphere.speed_of_sound();
    let last_bin = ((HIGH_FADE_HZ[1] / rate * length as f64) as usize).min(length / 2 - 1);
    let pairs = |output: Output| -> Vec<Pair> {
        let toward = |r: &Route| {
            let d = (r.from - point).normalize_or_zero();
            DVec3::new(-d.x, -d.y, d.z)
        };
        routes.iter().map(|r| output.toward(toward(r), speed)).collect()
    };
    let ears = pairs(output);
    // Comparer deux têtes n'a de sens qu'à niveau égal : le plus fort paraît toujours meilleur.
    let gain = if output == Output::Sphere {
        gain * (energy(&field, point, &routes, &pairs(Output::Headphones))? / energy(&field, point, &routes, &ears)?).sqrt()
    } else {
        gain
    };
    // `[canal][oreille]` à la raie `k`.
    let at = |k: usize| {
        let f = k as f64 * rate / length as f64;
        let common = Bin::from_polar(gain * edges(f), TAU * f * shift);
        let mut sum = [[Bin::new(0.0, 0.0); 2]; Channel::ALL.len()];
        let mut each = ears.iter();
        field.each_pressure(point, &routes, f, |_, from, p| {
            let pair = each.next().expect("une paire par trajet");
            let ears = pair.gains(f).map(|gain| Bin::new(p.re, p.im) * common * gain);
            for (channel, send) in sum.iter_mut().zip(from.sends) {
                channel.iter_mut().zip(ears).for_each(|(s, ear)| *s += ear * send);
            }
        });
        sum
    };
    // Le continu et la dernière raie restent nuls.
    let mut bins = vec![[[Bin::new(0.0, 0.0); 2]; Channel::ALL.len()]; length / 2 + 1];
    // L'aigu coûte plus cher que le grave : chaque cœur prend des raies de partout.
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|scope| {
        let at = &at;
        let workers: Vec<_> = (0..threads)
            .map(|t| scope.spawn(move || (1 + t..=last_bin).step_by(threads).map(|k| (k, at(k))).collect::<Vec<_>>()))
            .collect();
        for worker in workers {
            worker.join().expect("calcul interrompu").into_iter().for_each(|(k, v)| bins[k] = v);
        }
    });
    let inverse = RealFftPlanner::<f64>::new().plan_fft_inverse(length);
    let impulse = |channel: usize, ear: usize| -> Result<Vec<f32>, String> {
        let mut spectrum: Vec<Bin<f64>> = bins.iter().map(|b| b[channel][ear]).collect();
        let mut out = vec![0.0; length];
        inverse.process(&mut spectrum, &mut out).map_err(|e| e.to_string())?;
        Ok(out.into_iter().map(|v| v as f32).collect())
    };
    let channels = Channel::ALL.into_iter().enumerate();
    let channels = channels.map(|(c, channel)| Ok(Heard { channel, ears: [impulse(c, 0)?, impulse(c, 1)?] }));
    Ok(Listening {
        sample_rate_hz,
        channels: channels.collect::<Result<_, String>>()?,
        lead_s: LEAD_S,
        relative_db: here - reference,
    })
}
