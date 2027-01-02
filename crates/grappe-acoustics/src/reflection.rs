//! Ce que renvoient le sol et les objets : où le son rebondit, et ce qu'il en reste.
//!
//! **Où.** Chaque plan agit comme un miroir. Au lieu de déplacer l'enceinte, on reflète
//! l'auditeur : ses ballons donnent alors d'eux-mêmes la bonne direction de départ. Un trajet
//! rebondit une fois ; ou deux, si l'un des deux plans est le sol.
//!
//! **Combien.** Un matériau rend la part d'énergie que son absorption et sa diffusion laissent,
//! sans tourner la phase. Un sol poreux, lui, répond par son impédance et en onde sphérique
//! (Weyl – Van der Pol) : au ras de l'herbe, l'onde plane annulerait le grave des subs posés.
//!
//! **Taille.** Une face renvoie moins bien les ondes plus grandes qu'elle : sous sa fréquence
//! limite (Rindel, 1986), elle perd 6 dB par octave.
//!
//! **Ce que le calcul ne fait pas** : diffraction, réverbération, retour de la part diffusée. Une
//! face arrête les trajets réfléchis, pas le son direct.

use super::material::{Material, MaterialFamily, Nature, SURFACE_BANDS_HZ};
use glam::{DAffine3, DVec3};
use num_complex::Complex64;
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};
use std::sync::LazyLock;

/// En dessous, une face ne renvoie presque rien : elle n'est pas gardée, m².
pub const MIN_AREA_M2: f64 = 1.0;
/// Borne le temps de calcul : les plus grandes passent d'abord.
pub const MAX_FACES: usize = 200;
/// Deux triangles du même plan : écart admis, m, puis angle.
const FLAT_M: f64 = 0.01;
const FLAT_COS: f64 = 0.9998;
/// Des sommets plus proches n'en font qu'un, m.
const WELD_M: f64 = 0.001;
/// Un point si près d'un plan est dessus, m.
const TOUCH_M: f64 = 1e-3;

type Triangle = [DVec3; 3];

/// Le côté d'une face qui voit l'air.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    /// Celui de sa normale.
    Front,
    Back,
    Both,
}

/// Une partie plane d'un objet, d'un seul tenant.
#[derive(Clone, Debug)]
pub struct Face {
    normal: DVec3,
    /// Un point du plan.
    on: DVec3,
    pub area_m2: f64,
    pub open: Open,
    triangles: Vec<Triangle>,
    center: DVec3,
    radius: f64,
}

/// Où une demi-droite perce un triangle, en multiples de `ray`.
fn pierced([a, b, c]: &Triangle, from: DVec3, ray: DVec3) -> Option<f64> {
    let (u, v) = (*b - *a, *c - *a);
    let p = ray.cross(v);
    let det = u.dot(p);
    if det == 0.0 {
        return None;
    }
    let s = from - *a;
    let (x, q) = (s.dot(p) / det, s.cross(u));
    let y = ray.dot(q) / det;
    // Le bord appartient aux deux triangles : sans marge, un rayon passerait entre eux.
    (x >= -1e-9 && y >= -1e-9 && x + y <= 1.0 + 1e-9).then(|| v.dot(q) / det)
}

impl Face {
    /// Les faces planes d'un maillage en mètres, de la plus grande à la plus petite, et combien
    /// sont laissées de côté.
    pub fn of(points: &[DVec3], triangles: &[[usize; 3]]) -> (Vec<Face>, usize) {
        let mut welded: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
        let key = |p: DVec3| (p / WELD_M).round().to_array().map(|v| v as i64);
        let all: Vec<Triangle> = triangles.iter().map(|t| t.map(|i| points[i])).collect();
        let cross: Vec<DVec3> = all.iter().map(|[a, b, c]| (*b - *a).cross(*c - *a)).collect();
        for (i, t) in all.iter().enumerate() {
            t.iter().for_each(|p| welded.entry(key(*p)).or_default().push(i));
        }
        let mut order: Vec<usize> = (0..all.len()).filter(|&i| cross[i].length() > 1e-12).collect();
        order.sort_by(|a, b| cross[*b].length_squared().total_cmp(&cross[*a].length_squared()));
        let mut taken = vec![false; all.len()];
        let mut faces = Vec::new();
        for seed in order {
            if std::mem::replace(&mut taken[seed], true) {
                continue;
            }
            let (normal, on) = (cross[seed].normalize(), all[seed][0]);
            let (mut mine, mut next) = (vec![seed], 0);
            while next < mine.len() {
                for p in all[mine[next]] {
                    for &i in &welded[&key(p)] {
                        // Un fichier peut mêler les sens : le même plan, vu d'un côté ou de l'autre.
                        let flat = cross[i].normalize_or_zero().dot(normal).abs() > FLAT_COS
                            && all[i].iter().all(|q| (*q - on).dot(normal).abs() < FLAT_M);
                        if !taken[i] && flat {
                            taken[i] = true;
                            mine.push(i);
                        }
                    }
                }
                next += 1;
            }
            let area_m2 = mine.iter().map(|&i| cross[i].length() / 2.0).sum();
            if area_m2 >= MIN_AREA_M2 {
                let triangles: Vec<Triangle> = mine.iter().map(|&i| all[i]).collect();
                faces.push(Self::new(normal, on, area_m2, triangles));
            }
        }
        faces.sort_by(|a, b| b.area_m2.total_cmp(&a.area_m2));
        let dropped = faces.len().saturating_sub(MAX_FACES);
        faces.truncate(MAX_FACES);
        // Dedans ou dehors : on compte ce qu'on traverse en s'éloignant. De biais, pour ne pas
        // suivre une arête.
        faces.retain_mut(|f| {
            let [a, b, c] = f.triangles[0];
            let from = a * 0.5 + b * 0.3 + c * 0.2;
            let skew = f.normal.any_orthonormal_vector() * 0.0137 + f.normal.cross(f.normal.any_orthonormal_vector()) * 0.0071;
            let outside = |side: f64| {
                let ray = f.normal * side + skew;
                all.iter().filter(|t| pierced(t, from, ray).is_some_and(|d| d > FLAT_M)).count() % 2 == 0
            };
            f.open = match (outside(1.0), outside(-1.0)) {
                (true, true) => Open::Both,
                (true, false) => Open::Front,
                (false, true) => Open::Back,
                // Noyée dans la matière.
                (false, false) => return false,
            };
            true
        });
        (faces, dropped)
    }

    fn new(normal: DVec3, on: DVec3, area_m2: f64, triangles: Vec<Triangle>) -> Self {
        let corners = || triangles.iter().flatten();
        let (low, high) = corners().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), p| (l.min(*p), h.max(*p)));
        let center = (low + high) / 2.0;
        let radius = corners().map(|p| (*p - center).length()).fold(0.0, f64::max) + TOUCH_M;
        Self { normal, on, area_m2, open: Open::Both, triangles, center, radius }
    }

    /// La même, posée ailleurs sans être déformée.
    pub fn moved(&self, by: &DAffine3) -> Self {
        let triangles = self.triangles.iter().map(|t| t.map(|p| by.transform_point3(p))).collect();
        let face = Self::new(by.transform_vector3(self.normal), by.transform_point3(self.on), self.area_m2, triangles);
        Self { open: self.open, ..face }
    }

    /// Ce point du plan est-il dans la face ?
    fn holds(&self, p: DVec3) -> bool {
        (p - self.center).length_squared() <= self.radius * self.radius
            && self.triangles.iter().any(|t| pierced(t, p + self.normal, -self.normal).is_some())
    }

    fn blocks(&self, from: DVec3, to: DVec3) -> bool {
        let [a, b] = [from, to].map(|p| (p - self.on).dot(self.normal));
        // Un bout posé dessus ne la traverse pas.
        a * b < 0.0 && a.abs() > TOUCH_M && b.abs() > TOUCH_M && self.holds(from + (to - from) * (a / (a - b)))
    }
}

/// Un plan qui renvoie le son. Sans face : le sol, plat et sans fin à `z = 0`.
#[derive(Clone, Debug)]
pub struct Reflector<'a> {
    pub face: Option<Face>,
    pub material: &'a Material,
}

impl Reflector<'_> {
    fn plane(&self) -> (DVec3, DVec3) {
        self.face.as_ref().map_or((DVec3::Z, DVec3::ZERO), |f| (f.normal, f.on))
    }

    fn mirror(&self, p: DVec3) -> DVec3 {
        let (normal, on) = self.plane();
        p - normal * (2.0 * (p - on).dot(normal))
    }

    /// Où rebondit le son qui va de `from` à `to`, et le cosinus de son incidence.
    fn bounce(&self, from: DVec3, to: DVec3) -> Option<(DVec3, f64)> {
        let (normal, on) = self.plane();
        let [mut a, mut b] = [from, to].map(|p| (p - on).dot(normal));
        let behind = if a.abs() > TOUCH_M { a < 0.0 } else { b < 0.0 };
        let open = self.face.as_ref().map_or(Open::Front, |f| f.open);
        if open == (if behind { Open::Front } else { Open::Back }) {
            return None;
        }
        if behind {
            (a, b) = (-a, -b);
        }
        // Un point posé dessus peut se trouver un rien derrière.
        if a < -TOUCH_M || b < -TOUCH_M {
            return None;
        }
        let (a, b) = (a.max(0.0), b.max(0.0));
        if a + b <= TOUCH_M {
            return None;
        }
        let path = self.mirror(to) - from;
        let at = from + path * (a / (a + b));
        self.face.as_ref().is_none_or(|f| f.holds(at)).then(|| (at, ((a + b) / path.length()).min(1.0)))
    }
}

/// Un rebond : sur qui, sous quel angle, et la fréquence sous laquelle la face est trop petite.
#[derive(Clone, Copy, Debug)]
struct Hit {
    on: usize,
    cos: f64,
    limit_hz: f64,
}

/// Un trajet réfléchi, d'une enceinte à un point.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Path {
    /// Son numéro parmi les suites de plans : les enceintes d'une grappe s'y retrouvent.
    pub way: usize,
    /// L'auditeur, vu dans les miroirs : l'enceinte rayonne vers lui en ligne droite.
    pub toward: DVec3,
    /// D'où l'auditeur croit entendre l'enceinte.
    pub image: DVec3,
    hits: [Option<Hit>; 2],
}

/// Tout ce qui renvoie le son dans une scène.
#[derive(Clone, Debug, Default)]
pub struct Reflections<'a> {
    reflectors: Vec<Reflector<'a>>,
    /// Suites de plans, dans l'ordre où le son les touche.
    ways: Vec<(usize, Option<usize>)>,
    /// Faces laissées de côté, trop nombreuses.
    pub dropped: usize,
}

impl<'a> Reflections<'a> {
    pub fn new(ground: Option<&'a Material>, mut faces: Vec<Reflector<'a>>) -> Self {
        let area = |r: &Reflector| r.face.as_ref().map_or(0.0, |f| f.area_m2);
        faces.sort_by(|a, b| area(b).total_cmp(&area(a)));
        let dropped = faces.len().saturating_sub(MAX_FACES);
        faces.truncate(MAX_FACES);
        let mut ways: Vec<_> = (0..faces.len()).map(|i| (i, None)).collect();
        if let Some(material) = ground {
            let last = faces.len();
            ways.push((last, None));
            ways.extend((0..last).flat_map(|i| [(i, Some(last)), (last, Some(i))]));
            faces.push(Reflector { face: None, material });
        }
        Self { reflectors: faces, ways, dropped }
    }

    pub fn is_empty(&self) -> bool {
        self.reflectors.is_empty()
    }

    pub fn ground(&self) -> Option<&Material> {
        self.reflectors.iter().find(|r| r.face.is_none()).map(|r| r.material)
    }

    pub fn faces(&self) -> usize {
        self.reflectors.iter().filter(|r| r.face.is_some()).count()
    }

    /// Rien entre deux points, sauf les plans où le trajet rebondit.
    fn clear(&self, from: DVec3, to: DVec3, touched: [usize; 2]) -> bool {
        let mut others = self.reflectors.iter().enumerate().filter(|(i, _)| !touched.contains(i));
        others.all(|(_, r)| r.face.as_ref().is_none_or(|f| !f.blocks(from, to)))
    }

    /// Les trajets réfléchis d'une enceinte à un point.
    pub(crate) fn paths(&self, source: DVec3, point: DVec3, speed: f64, mut take: impl FnMut(Path)) {
        for (way, &(first, second)) in self.ways.iter().enumerate() {
            let one = &self.reflectors[first];
            let two = second.map(|i| (i, &self.reflectors[i]));
            let target = two.map_or(point, |(_, r)| r.mirror(point));
            let Some((a, cos)) = one.bounce(source, target) else { continue };
            let toward = one.mirror(target);
            let length = (toward - source).length();
            let hit = |on: usize, at: DVec3, cos: f64, from: DVec3| {
                // Rindel : c·a* / (2·S·cos θ), a* étant deux fois les deux distances en parallèle.
                let before = (at - from).length();
                let apart = 2.0 * before * (length - before).max(0.0) / length;
                let limit_hz = self.reflectors[on].face.as_ref().map_or(0.0, |f| speed * apart / (2.0 * f.area_m2 * cos.max(1e-6)));
                Some(Hit { on, cos, limit_hz })
            };
            let touched = [first, second.unwrap_or(first)];
            let (hits, image, free) = match two {
                None => ([hit(first, a, cos, source), None], one.mirror(source), self.clear(source, a, touched) && self.clear(a, point, touched)),
                Some((i, r)) => {
                    let Some((b, cos_b)) = r.bounce(a, point) else { continue };
                    let image = r.mirror(one.mirror(source));
                    // Entre deux plans qui se touchent, seuls les autres peuvent gêner.
                    let free = self.clear(source, a, touched) && self.clear(a, b, touched) && self.clear(b, point, touched);
                    // Du second rebond, l'enceinte est vue dans le premier miroir.
                    ([hit(first, a, cos, source), hit(i, b, cos_b, one.mirror(source))], image, free)
                }
            };
            if free {
                take(Path { way, toward, image, hits });
            }
        }
    }

    /// Comment chaque plan répond à une fréquence.
    pub(crate) fn reactions(&self, f: f64) -> Vec<Reaction> {
        self.reflectors.iter().map(|r| r.material.reaction(f)).collect()
    }
}

impl Path {
    /// Ce qui reste de la pression après les rebonds, `length` étant la longueur du trajet.
    pub fn kept(&self, reactions: &[Reaction], f: f64, length: f64, speed: f64) -> Complex64 {
        let each = self.hits.iter().flatten().map(|h| {
            let small = if f < h.limit_hz { f / h.limit_hz } else { 1.0 };
            reactions[h.on].reflected(h.cos, TAU * f / speed * length) * small
        });
        each.product()
    }
}

/// Un matériau à une fréquence donnée.
#[derive(Clone, Copy, Debug)]
pub struct Reaction {
    /// Part de la pression qui repart comme d'un miroir, diffusion déduite.
    kept: f64,
    /// Admittance d'un sol poreux, rapportée à l'air ; son absorption est alors dedans.
    admittance: Option<Complex64>,
}

impl Material {
    pub fn reaction(&self, f: f64) -> Reaction {
        let at = |shares: &[f64; 6]| {
            let x = (f / SURFACE_BANDS_HZ[0]).log2().clamp(0.0, 5.0);
            let i = (x as usize).min(4);
            shares[i] + (shares[i + 1] - shares[i]) * (x - i as f64)
        };
        let mirrored = 1.0 - at(&self.scattering);
        let porous = self.matter.as_ref().filter(|m| self.family == MaterialFamily::Ground && matches!(m.nature, Nature::Porous { .. }));
        match porous {
            Some(matter) => Reaction { kept: mirrored.sqrt(), admittance: Some(matter.impedance(f).inv()) },
            None => Reaction { kept: (mirrored * (1.0 - at(&self.absorption))).sqrt(), admittance: None },
        }
    }
}

impl Reaction {
    /// Facteur de réflexion, pour un cosinus d'incidence et un trajet long de `kr` radians.
    /// Convention `e^(+jωt)`.
    pub fn reflected(&self, cos: f64, kr: f64) -> Complex64 {
        let Some(admittance) = self.admittance else { return self.kept.into() };
        let plane = (cos - admittance) / (cos + admittance);
        // La formule s'écrit d'habitude en `e^(−jωt)` : on y passe en conjuguant.
        let w = Complex64::new(0.5, 0.5) * kr.sqrt() * (admittance.conj() + cos);
        let ground = (1.0 + Complex64::i() * PI.sqrt() * w * faddeeva(w)).conj();
        (plane + (1.0 - plane) * ground) * self.kept
    }
}

/// `e^(−z²)·erfc(−jz)`, pour `Im z ≥ 0` (Weideman, 1994).
pub fn faddeeva(z: Complex64) -> Complex64 {
    const N: usize = 32;
    static SERIES: LazyLock<(f64, [f64; N])> = LazyLock::new(|| {
        let l = (N as f64 / std::f64::consts::SQRT_2).sqrt();
        let m = 2 * N as i32;
        let term = |n: usize| {
            let sum: f64 = (1 - m..m)
                .map(|k| {
                    let angle = f64::from(k) * PI / f64::from(m);
                    let t = l * (angle / 2.0).tan();
                    (-t * t).exp() * (l * l + t * t) * ((n + 1) as f64 * angle).cos()
                })
                .sum();
            sum / f64::from(2 * m)
        };
        (l, std::array::from_fn(term))
    });
    if z.im < 0.0 {
        return 2.0 * (-z * z).exp() - faddeeva(-z);
    }
    let (l, series) = &*SERIES;
    let iz = Complex64::i() * z;
    let turned = (l + iz) / (l - iz);
    let sum = series.iter().rev().fold(Complex64::new(0.0, 0.0), |p, a| p * turned + a);
    2.0 * sum / (l - iz).powi(2) + 1.0 / (PI.sqrt() * (l - iz))
}
