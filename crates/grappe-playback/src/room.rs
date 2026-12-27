//! Les réponses d'une place, découpées en blocs et passées en fréquence.

use crate::BLOCK;
use realfft::num_complex::Complex;
use realfft::RealFftPlanner;

pub(crate) type Spectrum = Vec<Complex<f32>>;

pub struct Room {
    /// `[canal][oreille][bloc]` ; `None` : ce bloc est nul.
    pub(crate) parts: Vec<[Vec<Option<Spectrum>>; 2]>,
    /// Niveau par rapport à la moyenne du public, dB.
    pub(crate) relative_db: f64,
}

impl Room {
    /// Une paire de réponses, oreille gauche puis droite, par canal du morceau.
    pub fn new(channels: &[[Vec<f32>; 2]], relative_db: f64) -> Self {
        let forward = RealFftPlanner::<f32>::new().plan_fft_forward(2 * BLOCK);
        let split = |impulse: &Vec<f32>| -> Vec<Option<Spectrum>> {
            let part = |chunk: &[f32]| {
                if chunk.iter().all(|v| *v == 0.0) {
                    return None;
                }
                // La transformée inverse n'est pas normalisée : on le fait ici.
                let mut time = vec![0.0; 2 * BLOCK];
                time.iter_mut().zip(chunk).for_each(|(t, v)| *t = v / (2 * BLOCK) as f32);
                let mut spectrum = forward.make_output_vec();
                forward.process(&mut time, &mut spectrum).expect("longueurs fixes");
                Some(spectrum)
            };
            impulse.chunks(BLOCK).map(part).collect()
        };
        Self { parts: channels.iter().map(|ears| [split(&ears[0]), split(&ears[1])]).collect(), relative_db }
    }

    /// Le morceau tel quel : L à gauche, R à droite, avec le retard des autres places
    /// pour passer de l'un à l'autre sans saut.
    pub fn dry(delay: usize) -> Self {
        let mut late = vec![0.0; delay + 1];
        late[delay] = 1.0;
        Self::new(&[[late.clone(), Vec::new()], [Vec::new(), late]], 0.0)
    }

    pub(crate) fn blocks(&self) -> usize {
        self.parts.iter().flatten().map(Vec::len).max().unwrap_or(0)
    }
}
