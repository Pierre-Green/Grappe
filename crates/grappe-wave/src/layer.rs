//! Les bords ouverts : une couche où le son s'éteint sans se refléter.
//!
//! C'est une couche « parfaitement adaptée » (Bérenger, 1994) : la pression y est partagée entre
//! les trois axes, et chaque part n'est freinée que dans la direction qui sort. Le son qui longe
//! le bord ne perd donc rien.
//!
//! Le schéma se découpe exactement ainsi : le long de x, la pente de la pression est lissée avec
//! celles des rangées voisines (2/3 pour la sienne, 1/12 pour chacune des quatre autres). Là où
//! le frein est nul, c'est le même calcul que dans l'air. Aucun objet n'entre dans la couche ; le
//! sol, si.

use crate::dispersion::{Dispersion, COURANT_SQ};

/// Ce qui reste d'une onde de face après un aller-retour.
const LEFT: f64 = 1e-6;
/// Le lissage de la pente.
pub const OWN: f32 = 2.0 / 3.0;
pub const BESIDE: f32 = 1.0 / 12.0;

/// La mémoire d'un point : ses parts de pression le long de x et de y, puis ce qui lui arrive de
/// chacun de ses six voisins, le précédent d'abord.
pub type State = [f32; 8];

/// Les points de la couche, et le frein le long de chaque axe.
pub struct Layer {
    /// Triés.
    pub nodes: Vec<u32>,
    /// Frein par axe, tous bout à bout : x, puis y, puis z.
    pub brake: Vec<f32>,
    pub starts: [usize; 3],
    /// Le bas est un sol.
    pub closed: bool,
}

impl Layer {
    /// `cells` : son épaisseur, en mailles.
    pub fn new(size: [usize; 3], cells: usize, closed: bool, d: &Dispersion, speed: f64) -> Self {
        let thick = cells as f64 * d.step_m;
        let most = -LEFT.ln() * 3.0 * speed / (2.0 * thick) * d.dt_s / 2.0;
        let mut brake = Vec::new();
        let starts = std::array::from_fn(|axis| {
            let start = brake.len();
            let n = size[axis];
            brake.extend((0..n).map(|i| {
                // Le premier et le dernier point sont hors de l'air.
                let low = if axis == 2 && closed { 0 } else { (cells + 1).saturating_sub(i) };
                let high = (cells + 2 + i).saturating_sub(n);
                (most * (low.max(high) as f64 / cells as f64).powi(2)) as f32
            }));
            start
        });
        let mut out = Self { nodes: Vec::new(), brake, starts, closed };
        let [nx, ny, nz] = size;
        for k in 1..nz - 1 {
            for j in 1..ny - 1 {
                let rest = out.brake[starts[1] + j] + out.brake[starts[2] + k];
                let row = (k * ny + j) * nx;
                out.nodes.extend((1..nx - 1).filter(|i| rest + out.brake[starts[0] + i] > 0.0).map(|i| (row + i) as u32));
            }
        }
        out
    }

    /// Un pas pour un point. Rend de combien sa pression change.
    pub fn step(&self, p: &[f32], node: usize, place: [usize; 3], strides: [usize; 3], state: &mut State) -> f32 {
        let here = p[node];
        // Le reste de la pression, parois et sol compris, revient à la part verticale.
        let parts = [state[0], state[1], here - state[0] - state[1]];
        let mut change = 0.0;
        for axis in 0..3 {
            let brakes = &self.brake[self.starts[axis]..];
            let brake = brakes[place[axis]];
            let beside = [(axis + 1) % 3, (axis + 2) % 3];
            let mut arrives = 0.0;
            for side in 0..2 {
                let flow = &mut state[2 + 2 * axis + side];
                if self.closed && axis == 2 && side == 0 && place[2] == 1 {
                    continue;
                }
                let (next, there) = if side == 0 { (node - strides[axis], place[axis] - 1) } else { (node + strides[axis], place[axis] + 1) };
                let straight = p[next] - here;
                let mut pull = OWN * straight;
                for b in beside {
                    // Le reflet dans le sol.
                    pull += BESIDE * if self.closed && b == 2 && place[2] == 1 { straight } else { p[next - strides[b]] - p[node - strides[b]] };
                    pull += BESIDE * (p[next + strides[b]] - p[node + strides[b]]);
                }
                let half = 0.5 * (brake + brakes[there]);
                *flow = ((1.0 - half) * *flow + COURANT_SQ as f32 * pull) / (1.0 + half);
                arrives += *flow;
            }
            let moved = (arrives - 2.0 * brake * parts[axis]) / (1.0 + brake);
            change += moved;
            if axis < 2 {
                state[axis] += moved;
            }
        }
        change
    }
}
