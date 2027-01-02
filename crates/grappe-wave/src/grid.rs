//! L'air découpé en points, et les parois qui passent entre eux.

use crate::cube::{self, NEIGHBOURS};
use crate::dispersion::Dispersion;
use glam::DVec3;
use std::collections::HashMap;

/// Une paroi passe entre ce point et le suivant le long de x, y ou z.
const CUT: [u8; 3] = [1, 2, 4];
/// Dans la matière d'un objet plein.
const INSIDE: u8 = 8;
/// Au moins un de ses cubes est coupé.
const SPECIAL: u8 = 16;
/// Une paroi étanche le sépare du suivant, le long de x, y ou z.
const SEALED: [u8; 3] = [32, 64, 128];

/// Ce qui passe entre deux points.
#[derive(Clone, Copy, Debug)]
pub struct Crossing {
    pub skin: usize,
    /// Part de la face que la paroi occupe vraiment : une paroi de biais monte en escalier.
    pub area: f32,
    /// Part de l'échange qui reste, de 0 à 1.
    pub through: f32,
}

pub struct Grid {
    /// Points par axe, bords compris : le premier et le dernier restent à zéro.
    pub size: [usize; 3],
    pub origin: DVec3,
    pub step: f64,
    flags: Vec<u8>,
    crossings: HashMap<u64, Crossing>,
}

/// Un point près d'une paroi : ses liens avec ses 18 voisins, et les parois qui le touchent.
pub struct Special {
    pub node: u32,
    pub links: [f32; 18],
    pub walls: Vec<Crossing>,
}

/// Une lecture entre les points : lequel, son poids, et la pente de ce poids, par mètre.
pub type Stencil = Vec<(u32, f64, DVec3)>;

/// Poids de quatre points à -1, 0, 1, 2 autour de `t`, et leur pente.
fn cubic(t: f64) -> [(f64, f64); 4] {
    [
        (-t * (t - 1.0) * (t - 2.0) / 6.0, -(3.0 * t * t - 6.0 * t + 2.0) / 6.0),
        ((t + 1.0) * (t - 1.0) * (t - 2.0) / 2.0, (3.0 * t * t - 4.0 * t - 1.0) / 2.0),
        (-(t + 1.0) * t * (t - 2.0) / 2.0, -(3.0 * t * t - 2.0 * t - 2.0) / 2.0),
        ((t + 1.0) * t * (t - 1.0) / 6.0, (3.0 * t * t - 1.0) / 6.0),
    ]
}

/// Le long d'un axe : au cube, en ligne droite, ou le point le plus proche.
fn along(order: usize, t: f64, start: usize) -> [(f64, f64); 4] {
    match order {
        0 => cubic(t),
        1 => [(0.0, 0.0), (1.0 - t, -1.0), (t, 1.0), (0.0, 0.0)],
        _ => std::array::from_fn(|i| (if i == start { 1.0 } else { 0.0 }, 0.0)),
    }
}

impl Grid {
    /// Ce qu'il faut pour contenir une boîte et un bord de `cells` mailles : points par axe, et
    /// origine.
    pub fn shape(low: DVec3, high: DVec3, step: f64, cells: usize, ground: bool) -> ([usize; 3], DVec3) {
        let margin = cells as f64 * step;
        // Un décalage quelconque : un mur ne tombe pas juste sur une rangée de points.
        let mut origin = low - DVec3::splat(margin) - DVec3::new(1.3713, 1.4519, 1.3181) * step;
        let end = high + DVec3::splat(margin + 1.5 * step);
        if ground {
            // Le sol passe à mi-chemin entre la première rangée, hors de l'air, et la suivante.
            origin.z = -0.5 * step;
        }
        let size = ((end - origin) / step).ceil().max(DVec3::splat(4.0)).to_array().map(|v| v as usize + 1);
        (size, origin)
    }

    pub fn new(size: [usize; 3], origin: DVec3, step: f64) -> Self {
        let flags = vec![0; size.iter().product()];
        Self { size, origin, step, flags, crossings: HashMap::new() }
    }

    pub fn strides(&self) -> [isize; 18] {
        let [nx, ny, _] = self.size.map(|v| v as isize);
        NEIGHBOURS.map(|[x, y, z]| x as isize + nx * (y as isize + ny * z as isize))
    }

    pub fn index(&self, [i, j, k]: [usize; 3]) -> usize {
        (k * self.size[1] + j) * self.size[0] + i
    }

    pub fn place(&self, node: usize) -> [usize; 3] {
        let [nx, ny, _] = self.size;
        [node % nx, node / nx % ny, node / (nx * ny)]
    }

    fn cut(&mut self, node: usize, axis: usize, new: Crossing) {
        self.flags[node] |= CUT[axis];
        let known = self.crossings.entry(node as u64 * 3 + axis as u64).or_insert(new);
        // Deux parois dans la même maille : la plus étanche l'emporte.
        if new.through < known.through {
            *known = new;
        }
        if new.through == 0.0 {
            self.flags[node] |= SEALED[axis];
        }
    }

    pub fn add_ground(&mut self, skin: usize) {
        for j in 0..self.size[1] {
            for i in 0..self.size[0] {
                let node = self.index([i, j, 0]);
                self.cut(node, 2, Crossing { skin, area: 1.0, through: 0.0 });
            }
        }
    }

    /// Un objet. `solid` : plein, l'air n'y entre pas.
    pub fn add(&mut self, triangles: &[[DVec3; 3]], skin: usize, through: f32, solid: bool) {
        // Où les rangées de points le long de x percent l'objet.
        let mut pierced: HashMap<(usize, usize), Vec<f64>> = HashMap::new();
        let size = self.size;
        for t in triangles {
            let [a, b, c] = t.map(|p| (p - self.origin) / self.step);
            let normal = (b - a).cross(c - a).normalize_or_zero();
            let (low, high) = (a.min(b).min(c), a.max(b).max(c));
            for axis in 0..3 {
                let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                let flat = |p: DVec3| (p[u], p[v]);
                let area = |(px, py): (f64, f64), (qx, qy): (f64, f64), (rx, ry): (f64, f64)| (qx - px) * (ry - py) - (qy - py) * (rx - px);
                let whole = area(flat(a), flat(b), flat(c));
                if whole.abs() < 1e-12 {
                    continue;
                }
                let range = |i: usize| low[i].ceil().max(0.0) as usize..size[i].min((high[i].floor() + 1.0).max(0.0) as usize);
                for m in range(u) {
                    for n in range(v) {
                        let at = (m as f64, n as f64);
                        let share = [area(at, flat(b), flat(c)), area(flat(a), at, flat(c)), area(flat(a), flat(b), at)].map(|s| s / whole);
                        if share.iter().any(|s| *s < -1e-9) {
                            continue;
                        }
                        let x = a[axis] * share[0] + b[axis] * share[1] + c[axis] * share[2];
                        if solid && axis == 0 {
                            pierced.entry((m, n)).or_default().push(x);
                        }
                        if x < 0.0 || x.floor() as usize + 1 >= self.size[axis] {
                            continue;
                        }
                        let mut p = [0; 3];
                        (p[axis], p[u], p[v]) = (x.floor() as usize, m, n);
                        self.cut(self.index(p), axis, Crossing { skin, area: normal[axis].abs() as f32, through });
                    }
                }
            }
        }
        for ((j, k), mut at) in pierced {
            at.sort_by(f64::total_cmp);
            // Une arête appartient à deux triangles.
            at.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
            // Un objet mal fermé n'a pas d'intérieur sur cette rangée.
            for pair in at.chunks_exact(2).filter(|_| at.len() % 2 == 0) {
                for i in (pair[0].ceil().max(0.0) as usize)..self.size[0].min((pair[1].floor() + 1.0).max(0.0) as usize) {
                    let node = self.index([i, j, k]);
                    self.flags[node] |= INSIDE;
                }
            }
        }
    }

    /// Les points qu'une paroi touche, triés. À appeler une fois toutes les parois posées.
    pub fn specials(&mut self) -> Vec<Special> {
        let mut cubes: HashMap<u32, (u16, f32)> = HashMap::new();
        let steps = [1, self.size[0], self.size[0] * self.size[1]];
        for (key, crossing) in &self.crossings {
            let (node, axis) = ((key / 3) as usize, (key % 3) as usize);
            let place = self.place(node);
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for (du, dv) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                if place[u] < du || place[v] < dv || place[u] - du + 1 >= self.size[u] || place[v] - dv + 1 >= self.size[v] {
                    continue;
                }
                let corner = node - du * steps[u] - dv * steps[v];
                let cube = cubes.entry(corner as u32).or_insert((0, 1.0));
                cube.0 |= 1 << cube::side(axis, du << u | dv << v);
                cube.1 = cube.1.min(crossing.through);
            }
        }
        let offset = |c: usize| (0..3).map(|a| (c >> a & 1) * steps[a]).sum::<usize>();
        let whole = cube::links(0);
        let mut found: HashMap<u32, [f32; 18]> = HashMap::new();
        for (corner, (cut, through)) in cubes {
            let links = cube::links(cut);
            for a in 0..8 {
                let node = corner as usize + offset(a);
                let place = self.place(node);
                if (0..3).any(|i| place[i] == 0 || place[i] + 1 == self.size[i]) {
                    continue;
                }
                let mine = found.entry(node as u32).or_insert_with(|| std::array::from_fn(cube::regular));
                for (i, n) in NEIGHBOURS.iter().enumerate() {
                    let to: [i32; 3] = std::array::from_fn(|x| (a >> x & 1) as i32 + n[x]);
                    if to.iter().all(|v| (0..2).contains(v)) {
                        let b = (to[0] | to[1] << 1 | to[2] << 2) as usize;
                        mine[i] += (1.0 - through) * (links[a][b] - whole[a][b]);
                    }
                }
            }
        }
        let mut out: Vec<Special> = found
            .into_iter()
            .map(|(node, links)| {
                self.flags[node as usize] |= SPECIAL;
                let walls = (0..3).flat_map(|axis| [(node as usize, axis), (node as usize - steps[axis], axis)]);
                let walls = walls.filter_map(|(n, axis)| self.crossings.get(&(n as u64 * 3 + axis as u64)).copied()).collect();
                Special { node, links, walls }
            })
            .collect();
        out.sort_by_key(|s| s.node);
        self.crossings = HashMap::new();
        out
    }

    /// Les points où le son peut arriver depuis ceux de `from`.
    pub fn reached(&self, from: &[u32]) -> Vec<bool> {
        let mut out = vec![false; self.flags.len()];
        let steps = [1, self.size[0], self.size[0] * self.size[1]];
        let mut next: Vec<u32> = from.to_vec();
        while let Some(n) = next.pop() {
            let node = n as usize;
            if std::mem::replace(&mut out[node], true) {
                continue;
            }
            let place = self.place(node);
            for a in 0..3 {
                if place[a] + 2 < self.size[a] && self.flags[node] & SEALED[a] == 0 && !out[node + steps[a]] {
                    next.push((node + steps[a]) as u32);
                }
                if place[a] > 1 && self.flags[node - steps[a]] & SEALED[a] == 0 && !out[node - steps[a]] {
                    next.push((node - steps[a]) as u32);
                }
            }
        }
        out
    }

    fn open(&self, from: usize, axis: usize) -> bool {
        self.flags[from] & CUT[axis] == 0
    }

    /// Les 64 points autour d'une position, s'ils sont tous dans la grille : le premier, et où
    /// elle tombe dans la maille du milieu.
    fn block(&self, at: DVec3) -> Option<([usize; 3], DVec3)> {
        let p = (at - self.origin) / self.step;
        let base = p.floor();
        let fits = (0..3).all(|a| base[a] >= 1.0 && base[a] + 2.0 < self.size[a] as f64);
        // Sous la première rangée, entre elle et le sol : la maille commence hors de l'air.
        let sunk = base.z == 0.0 && (0..2).all(|a| base[a] >= 1.0 && base[a] + 2.0 < self.size[a] as f64);
        let first = base - DVec3::ONE;
        (fits || sunk).then(|| ([first.x as usize, first.y as usize, if sunk { 0 } else { first.z as usize }], if sunk { DVec3::new(p.x - base.x, p.y - base.y, -1.0 + p.z) } else { p - base }))
    }

    /// Les points qui serviront à lire la pression autour d'une position.
    pub fn around(&self, at: DVec3) -> impl Iterator<Item = u32> + '_ {
        let block = self.block(at);
        block.into_iter().flat_map(move |(first, _)| (0..64).map(move |c| self.index(std::array::from_fn(|a| first[a] + (c >> (2 * a) & 3)))))
            .filter(|n| self.flags[*n] & INSIDE == 0)
            .map(|n| n as u32)
    }

    /// Comment lire la pression à une position, ou y placer une enceinte, sans passer à travers
    /// une paroi. `known` : les points dont on dispose. `None` : dans la matière, ou hors de la
    /// grille.
    pub fn stencil(&self, at: DVec3, known: impl Fn(usize) -> bool) -> Option<Stencil> {
        let (first, t) = self.block(at)?;
        let node = |c: usize| self.index(std::array::from_fn(|a| first[a] + (c >> (2 * a) & 3)));
        let air = |c: usize| {
            let p: [usize; 3] = std::array::from_fn(|a| first[a] + (c >> (2 * a) & 3));
            (0..3).all(|a| p[a] > 0 && p[a] + 1 < self.size[a]) && self.flags[node(c)] & INSIDE == 0 && known(node(c))
        };
        let away = |c: usize| (DVec3::from_array(std::array::from_fn(|a| (c >> (2 * a) & 3) as f64 - 1.0)) - t).length_squared();
        let start = (0..64).filter(|c| air(*c)).min_by(|a, b| away(*a).total_cmp(&away(*b))).filter(|c| away(*c) < 3.0)?;
        let mut reached = 0u64;
        if (0..64).all(|c| air(c) && self.flags[node(c)] & SPECIAL == 0) {
            reached = u64::MAX;
        }
        let mut next = vec![start];
        while let Some(c) = next.pop() {
            if reached >> c & 1 == 1 {
                continue;
            }
            reached |= 1 << c;
            for a in 0..3 {
                let (one, i) = (1 << (2 * a), c >> (2 * a) & 3);
                if i < 3 && air(c + one) && self.open(node(c), a) {
                    next.push(c + one);
                }
                if i > 0 && air(c - one) && self.open(node(c - one), a) {
                    next.push(c - one);
                }
            }
        }
        let mut orders: Vec<[usize; 3]> = (0..27).map(|i| [i % 3, i / 3 % 3, i / 9]).collect();
        orders.sort_by_key(|o| o.iter().map(|v| v * v).sum::<usize>());
        orders.into_iter().find_map(|order| {
            let weights: [_; 3] = std::array::from_fn(|a| along(order[a], t[a], start >> (2 * a) & 3));
            let used = |c: usize| (0..3).all(|a| weights[a][c >> (2 * a) & 3] != (0.0, 0.0));
            if (0..3).any(|a| order[a] < 2 && !(-1e-9..=1.0).contains(&t[a])) || (0..64).any(|c| used(c) && reached >> c & 1 == 0) {
                return None;
            }
            let one = |c: usize| {
                let w: [_; 3] = std::array::from_fn(|a| weights[a][c >> (2 * a) & 3]);
                let slope = DVec3::new(w[0].1 * w[1].0 * w[2].0, w[0].0 * w[1].1 * w[2].0, w[0].0 * w[1].0 * w[2].1);
                (node(c) as u32, w[0].0 * w[1].0 * w[2].0, slope / self.step)
            };
            Some((0..64).filter(|c| used(*c)).map(one).collect())
        })
    }
}

/// Part de l'échange qui reste entre deux points séparés par une paroi souple : sa masse
/// s'ajoute à celle de l'air qu'ils poussent.
pub fn through(mass_kg_m2: Option<f64>, air_density: f64, d: &Dispersion) -> f32 {
    mass_kg_m2.map_or(0.0, |m| 1.0 / (1.0 + m / (air_density * d.step_m))) as f32
}
