//! Le dessin d'une caisse. Un GLL ne garde que des traits, sans les faces : on les retrouve
//! en cherchant les contours fermés.

use super::raw::Reader;
use super::turned;
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

/// Deux points plus proches se confondent, m.
const SAME_M: f64 = 0.001;
/// Au-delà, le fichier est abîmé ou trop détaillé : la caisse reste une boîte.
const MOST_POINTS: usize = 5000;
const MOST_CORNERS: usize = 60_000;
const LONGEST_LOOP: usize = 200;
/// Un volume fermé cache deux fois sa silhouette, un côté puis l'autre. Une caisse en
/// trapèze ne remplit pas tout son encombrement.
const LEAST_COVER: f64 = 1.2;

pub type Triangle = [DVec3; 3];
type Edge = (usize, usize);

/// Des traits entre des points, repère du `.grain`, m.
#[derive(Clone, Debug)]
pub struct Drawing {
    points: Vec<DVec3>,
    lines: Vec<Edge>,
}

fn edge(a: usize, b: usize) -> Edge {
    (a.min(b), a.max(b))
}

impl Drawing {
    pub fn read(mut from: Reader) -> Result<Self, String> {
        let mirrored = from.u32()? == 1;
        from.take(8)?;
        let mut points = from.list()?.into_iter().map(|mut p| {
            p.u32()?;
            Ok(turned([p.f64()?, p.f64()?, p.f64()?]))
        }).collect::<Result<Vec<_>, String>>()?;
        let half = points.len();
        if mirrored {
            points.extend_from_within(..);
            points[half..].iter_mut().for_each(|p| p.y = -p.y);
        }
        // Des traits illisibles n'enlèvent pas ses cotes à la caisse.
        let lines = Self::read_lines(&mut from, half, mirrored).unwrap_or_default();
        Ok(Self { points, lines })
    }

    /// Les points y sont numérotés à partir de 1. Dans un dessin par moitié, −3 est l'image du
    /// troisième de l'autre côté, et chaque trait vaut aussi pour son image.
    fn read_lines(from: &mut Reader, points: usize, mirrored: bool) -> Result<Vec<Edge>, String> {
        let find = |number: u32| {
            let number = number as i32;
            let at = (number.unsigned_abs() as usize).wrapping_sub(1);
            (at < points && (number > 0 || mirrored)).then_some(if number > 0 { at } else { points + at }).ok_or("trait sans point")
        };
        let mut lines = from.list()?.into_iter().map(|mut l| {
            l.u32()?;
            Ok((find(l.u32()?)?, find(l.u32()?)?))
        }).collect::<Result<Vec<Edge>, String>>()?;
        if mirrored {
            let image = |i: usize| (i + points) % (2 * points);
            let images: Vec<Edge> = lines.iter().map(|(a, b)| (image(*a), image(*b))).collect();
            lines.extend(images);
        }
        Ok(lines)
    }

    pub fn enlarge(&mut self, times: f64) {
        self.points.iter_mut().for_each(|p| *p *= times);
    }

    /// Les coins du volume qui contient tout.
    pub fn corners(&self) -> Result<[DVec3; 2], String> {
        let low = self.points.iter().copied().reduce(DVec3::min).ok_or("aucun point")?;
        let high = self.points.iter().copied().reduce(DVec3::max).ok_or("aucun point")?;
        let size = high - low;
        if !self.points.iter().all(|p| p.is_finite()) || size.min_element() < 0.01 || size.max_element() > 10.0 {
            return Err("cotes invraisemblables".into());
        }
        Ok([low, high])
    }

    /// Les faces, retrouvées. Vide : le dessin ne ferme pas la caisse, on n'en montre pas un bout.
    pub fn triangles(&self) -> Vec<Triangle> {
        let Some([low, high]) = self.corners().ok().filter(|_| self.points.len() <= MOST_POINTS) else { return Vec::new() };
        let out: Vec<Triangle> = self.pieces().iter().flat_map(Piece::triangles).collect();
        // Ce que les faces cachent, vu dans chaque sens.
        let cover: DVec3 = out.iter().map(|[a, b, c]| (*b - *a).cross(*c - *a).abs() / 2.0).sum();
        let size = high - low;
        let whole = cover.cmpge(DVec3::new(size.y * size.z, size.x * size.z, size.x * size.y) * LEAST_COVER).all();
        if whole { out } else { Vec::new() }
    }

    /// De combien la caisse se resserre vers l'arrière, dessus et dessous comptés, degrés.
    pub fn taper_deg(&self) -> f64 {
        let Ok([low, high]) = self.corners() else { return 0.0 };
        let back = self.points.iter().filter(|p| p.x - low.x < 0.05 * (high.x - low.x)).map(|p| p.z);
        let (bottom, top) = back.fold((f64::MAX, f64::MIN), |(a, b), z| (a.min(z), b.max(z)));
        let missing = high.z - low.z - (top - bottom).max(0.0);
        2.0 * (missing / 2.0).atan2(high.x - low.x).to_degrees()
    }

    /// Les morceaux séparés, extrémités confondues et traits coupés là où un autre s'y pose.
    /// Un morceau plat est une marque sur une face, comme un connecteur.
    fn pieces(&self) -> Vec<Piece> {
        let mut points: Vec<DVec3> = Vec::new();
        let merged: Vec<usize> = self.points.iter().map(|p| {
            points.iter().position(|q| q.distance(*p) < SAME_M).unwrap_or_else(|| {
                points.push(*p);
                points.len() - 1
            })
        }).collect();
        let mut edges = BTreeSet::new();
        for (a, b) in self.lines.iter().map(|(a, b)| (merged[*a], merged[*b])).filter(|(a, b)| a != b) {
            let along = points[b] - points[a];
            let mut on: Vec<(f64, usize)> = points.iter().enumerate().filter_map(|(i, p)| {
                let t = (*p - points[a]).dot(along) / along.length_squared();
                let near = p.distance(points[a] + along * t) < SAME_M;
                (i != a && i != b && near && t > 0.0 && t < 1.0).then_some((t, i))
            }).collect();
            on.push((1.0, b));
            on.sort_by(|x, y| x.0.total_cmp(&y.0));
            let mut from = a;
            for (_, to) in on {
                edges.insert(edge(from, to));
                from = to;
            }
        }
        cap(&points, &mut edges);
        let mut group: Vec<usize> = (0..points.len()).collect();
        fn root(group: &[usize], mut i: usize) -> usize {
            while group[i] != i {
                i = group[i];
            }
            i
        }
        for (a, b) in &edges {
            let (a, b) = (root(&group, *a), root(&group, *b));
            group[a] = b;
        }
        let mut pieces: BTreeMap<usize, BTreeSet<Edge>> = BTreeMap::new();
        for e in edges {
            pieces.entry(root(&group, e.0)).or_default().insert(e);
        }
        pieces.into_values().map(|edges| Piece::new(&points, edges)).filter(|p| !p.is_flat()).collect()
    }
}

/// Une partie de caisse se dessine ouverte : ses montants s'arrêtent en l'air. On la ferme par
/// le tour des points au même niveau que ces bouts, d'aplomb sur les montants.
fn cap(points: &[DVec3], edges: &mut BTreeSet<Edge>) {
    let mut next = vec![Vec::new(); points.len()];
    for (a, b) in edges.iter() {
        next[*a].push(*b);
        next[*b].push(*a);
    }
    let mut ends: Vec<(usize, DVec3)> = next.iter().enumerate().filter(|(_, n)| n.len() == 1)
        .map(|(i, n)| (i, (points[i] - points[n[0]]).normalize())).collect();
    let found = |ends: &[(usize, DVec3)]| {
        let [first, rest @ ..] = ends else { return None };
        let of_kind: Vec<_> = rest.iter().filter(|e| e.1.dot(first.1) > 0.9).collect();
        let turn = |a: usize, b: usize| (points[a] - points[first.0]).cross(points[b] - points[first.0]);
        let pairs = of_kind.iter().flat_map(|a| of_kind.iter().map(move |b| (a.0, b.0)));
        let normal = pairs.map(|(a, b)| turn(a, b)).max_by(|a, b| a.length().total_cmp(&b.length()))?.try_normalize()?;
        let plane = Plane { normal, at: points[first.0].dot(normal) };
        let on = ends.iter().filter(|e| e.1.dot(first.1) > 0.9 && plane.near(points[e.0])).count();
        (normal.dot(first.1).abs() > 0.7 && on > 3).then_some(plane)
    };
    while !ends.is_empty() {
        if let Some(plane) = found(&ends) {
            let mut ring: Vec<usize> = (0..points.len()).filter(|i| !next[*i].is_empty() && plane.near(points[*i])).collect();
            plane.sort_around(&mut ring, points);
            edges.extend(sides(&ring));
            ends.retain(|e| !ring.contains(&e.0));
        } else {
            ends.remove(0);
        }
    }
}

struct Plane {
    normal: DVec3,
    at: f64,
}

impl Plane {
    fn holds(&self, p: DVec3) -> bool {
        (p.dot(self.normal) - self.at).abs() < 1.5 * SAME_M
    }

    /// Les bouts d'une caisse ouverte ne tombent pas tout à fait au même niveau.
    fn near(&self, p: DVec3) -> bool {
        (p.dot(self.normal) - self.at).abs() < 0.01
    }

    fn sort_around(&self, ring: &mut [usize], points: &[DVec3]) {
        let middle = ring.iter().map(|i| points[*i]).sum::<DVec3>() / ring.len() as f64;
        let u = self.normal.any_orthonormal_vector();
        let v = self.normal.cross(u);
        let angle = |i: usize| (points[i] - middle).dot(v).atan2((points[i] - middle).dot(u));
        ring.sort_by(|i, j| angle(*i).total_cmp(&angle(*j)));
    }
}

/// Un morceau d'un seul tenant.
struct Piece {
    points: Vec<DVec3>,
    edges: BTreeSet<Edge>,
    next: Vec<Vec<usize>>,
}

impl Piece {
    fn new(all: &[DVec3], edges: BTreeSet<Edge>) -> Self {
        let used: BTreeSet<usize> = edges.iter().flat_map(|(a, b)| [*a, *b]).collect();
        let place: HashMap<usize, usize> = used.iter().enumerate().map(|(new, old)| (*old, new)).collect();
        let edges: BTreeSet<Edge> = edges.iter().map(|(a, b)| edge(place[a], place[b])).collect();
        let points: Vec<DVec3> = used.iter().map(|i| all[*i]).collect();
        let mut next = vec![Vec::new(); points.len()];
        for (a, b) in &edges {
            next[*a].push(*b);
            next[*b].push(*a);
        }
        Self { points, edges, next }
    }

    /// Un plan par paire de traits qui se touchent. Les plus grands d'abord : leur direction
    /// est la plus sûre. `None` : trop de paires.
    fn planes(&self) -> Option<Vec<Plane>> {
        let mut corners = Vec::new();
        for (i, around) in self.next.iter().enumerate() {
            for (k, a) in around.iter().enumerate() {
                for b in &around[k + 1..] {
                    let (u, v) = (self.points[*a] - self.points[i], self.points[*b] - self.points[i]);
                    let cross = u.cross(v);
                    if cross.length() > 0.02 * u.length() * v.length() {
                        corners.push((cross.length(), cross.normalize(), i));
                    }
                }
                if corners.len() > MOST_CORNERS {
                    return None;
                }
            }
        }
        corners.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut planes: Vec<Plane> = Vec::new();
        for (_, normal, i) in corners {
            let p = self.points[i];
            if !planes.iter().any(|q| q.holds(p) && q.normal.dot(normal).abs() > 0.9999) {
                planes.push(Plane { normal, at: p.dot(normal) });
            }
        }
        Some(planes)
    }

    fn is_flat(&self) -> bool {
        self.planes().is_some_and(|all| all.first().is_none_or(|plane| self.points.iter().all(|p| plane.holds(*p))))
    }

    fn triangles(&self) -> Vec<Triangle> {
        let mut loops = Vec::new();
        for plane in self.planes().unwrap_or_default() {
            loops.extend(self.loops_in(&plane));
        }
        // Un trait borde deux faces. Ceux à qui il en manque bordent les faces courbes.
        let mut missing: BTreeMap<Edge, usize> = self.edges.iter().map(|e| (*e, 2)).collect();
        let mut turns = BTreeSet::new();
        for l in &loops {
            for e in sides(l) {
                missing.entry(e).and_modify(|n| *n = n.saturating_sub(1));
            }
            turns.extend(corners(l));
        }
        while let Some(found) = self.open_loop(&missing, &turns) {
            sides(&found).for_each(|e| *missing.get_mut(&e).expect("un trait du morceau") -= 1);
            turns.extend(corners(&found));
            loops.push(found);
        }
        loops.iter().flat_map(|l| filled(&l.iter().map(|i| self.points[*i]).collect::<Vec<_>>())).collect()
    }

    /// Les contours fermés d'un plan, sans autre trait dedans.
    fn loops_in(&self, plane: &Plane) -> Vec<Vec<usize>> {
        let u = plane.normal.any_orthonormal_vector();
        let v = plane.normal.cross(u);
        let flat = |i: usize| DVec2::new(self.points[i].dot(u), self.points[i].dot(v));
        let on: Vec<bool> = self.points.iter().map(|p| plane.holds(*p)).collect();
        let mut next: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (a, b) in self.edges.iter().filter(|(a, b)| on[*a] && on[*b]) {
            next.entry(*a).or_default().push(*b);
            next.entry(*b).or_default().push(*a);
        }
        // Un trait qui ne mène nulle part ne borde rien.
        while let Some(end) = next.iter().find(|(_, n)| n.len() < 2).map(|(i, _)| *i) {
            for other in next.remove(&end).unwrap_or_default() {
                if let Some(n) = next.get_mut(&other) {
                    n.retain(|i| *i != end);
                }
            }
        }
        for (i, around) in &mut next {
            around.sort_by(|a, b| (flat(*a) - flat(*i)).to_angle().total_cmp(&(flat(*b) - flat(*i)).to_angle()));
        }
        let (mut done, mut out) = (BTreeSet::new(), Vec::new());
        for (start, around) in &next {
            for first in around {
                let (mut at, mut to, mut found) = (*start, *first, Vec::new());
                while done.insert((at, to)) {
                    found.push(at);
                    let choices = &next[&to];
                    let back = choices.iter().position(|i| *i == at).expect("un trait se suit dans les deux sens");
                    (at, to) = (to, choices[(back + choices.len() - 1) % choices.len()]);
                }
                // Le tour extérieur se parcourt dans l'autre sens.
                let area: f64 = (0..found.len()).map(|k| flat(found[k]).perp_dot(flat(found[(k + 1) % found.len()]))).sum();
                let simple = found.iter().collect::<BTreeSet<_>>().len() == found.len();
                if area > 2.0 * SAME_M * SAME_M && simple && found.len() <= LONGEST_LOOP {
                    out.push(found);
                }
            }
        }
        out
    }

    /// Le plus court tour fait de traits à qui il manque une face. Là où trois traits ou plus se
    /// rejoignent, deux d'entre eux ne bordent ensemble qu'une seule face : `turns`, déjà prises.
    fn open_loop(&self, missing: &BTreeMap<Edge, usize>, turns: &BTreeSet<Corner>) -> Option<Vec<usize>> {
        let open = |a: usize, b: usize| missing.get(&edge(a, b)).is_some_and(|n| *n > 0);
        let free = |a: usize, at: usize, b: usize| a != b && (self.next[at].len() < 3 || !turns.contains(&corner(a, at, b)));
        // Ceux qui n'attendent qu'une face d'abord : leur tour est sans ambiguïté.
        let mut starts: Vec<_> = missing.iter().filter(|(_, n)| **n > 0).collect();
        starts.sort_by_key(|(_, n)| **n);
        starts.into_iter().find_map(|((a, b), _)| {
            // On avance de trait en trait, de a vers b, jusqu'à revenir en a.
            let mut from: HashMap<Edge, Edge> = HashMap::new();
            let mut line = VecDeque::from([(*a, *b)]);
            while let Some((before, at)) = line.pop_front() {
                for n in self.next[at].iter().copied().filter(|n| open(at, *n) && free(before, at, *n)) {
                    if n == *a && free(at, n, *b) {
                        let (mut found, mut step) = (vec![at], (before, at));
                        while let Some(previous) = from.get(&step) {
                            step = *previous;
                            found.push(step.1);
                        }
                        found.push(*a);
                        let simple = found.iter().collect::<BTreeSet<_>>().len() == found.len();
                        if simple && found.len() <= LONGEST_LOOP {
                            return Some(found);
                        }
                    } else if n != *a && n != *b && !from.contains_key(&(at, n)) {
                        from.insert((at, n), (before, at));
                        line.push_back((at, n));
                    }
                }
            }
            None
        })
    }
}

/// Un sommet et ses deux voisins sur un contour.
type Corner = (usize, Edge);

fn corner(a: usize, at: usize, b: usize) -> Corner {
    (at, edge(a, b))
}

fn corners(l: &[usize]) -> impl Iterator<Item = Corner> + '_ {
    let n = l.len();
    (0..n).map(move |k| corner(l[k], l[(k + 1) % n], l[(k + 2) % n]))
}

fn sides(l: &[usize]) -> impl Iterator<Item = Edge> + '_ {
    (0..l.len()).map(|k| edge(l[k], l[(k + 1) % l.len()]))
}

/// Remplit un contour, plat ou courbe, avec la plus petite surface possible. Sur un contour
/// plat, même creux, c'est exactement son intérieur.
fn filled(l: &[DVec3]) -> Vec<Triangle> {
    let n = l.len();
    let area = |a: usize, b: usize, c: usize| (l[b] - l[a]).cross(l[c] - l[a]).length();
    // Le moins cher pour fermer de i à j, et par quel point.
    let mut best = vec![(0.0, 0); n * n];
    for span in 2..n {
        for i in 0..n - span {
            let j = i + span;
            best[i * n + j] = (i + 1..j).map(|k| (best[i * n + k].0 + best[k * n + j].0 + area(i, k, j), k))
                .min_by(|a, b| a.0.total_cmp(&b.0)).expect("au moins un point entre les deux");
        }
    }
    let (mut out, mut left) = (Vec::new(), vec![(0, n - 1)]);
    while let Some((i, j)) = left.pop() {
        if j - i < 2 {
            continue;
        }
        let k = best[i * n + j].1;
        if area(i, k, j) > 1e-9 {
            out.push([l[i], l[k], l[j]]);
        }
        left.extend([(i, k), (k, j)]);
    }
    out
}

/// Un STL binaire, en mm.
pub fn to_stl(triangles: &[Triangle], center: DVec3) -> Vec<u8> {
    let mut out = vec![0; 80];
    out.extend((triangles.len() as u32).to_le_bytes());
    for [a, b, c] in triangles {
        let normal = (*b - *a).cross(*c - *a).normalize_or_zero();
        let place = |p: &DVec3| (*p - center) * 1000.0;
        for v in [normal, place(a), place(b), place(c)] {
            out.extend(v.to_array().iter().flat_map(|x| (*x as f32).to_le_bytes()));
        }
        out.extend([0; 2]);
    }
    out
}
