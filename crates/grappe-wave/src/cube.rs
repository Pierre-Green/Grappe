//! Un cube de huit points : ce qui lie chacun aux autres, selon les liens que les parois coupent.
//!
//! Le schéma entier est une somme de cubes. Un lien droit est partagé par quatre cubes, une
//! diagonale de face par deux.

/// Poids d'un lien droit et d'une diagonale de face, dans l'air.
pub const STRAIGHT: f32 = 1.0 / 3.0;
pub const DIAGONAL: f32 = 1.0 / 6.0;

/// Les 18 voisins d'un point.
pub const NEIGHBOURS: [[i32; 3]; 18] = [
    [1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1],
    [1, 1, 0], [-1, -1, 0], [1, -1, 0], [-1, 1, 0],
    [1, 0, 1], [-1, 0, -1], [1, 0, -1], [-1, 0, 1],
    [0, 1, 1], [0, -1, -1], [0, 1, -1], [0, -1, 1],
];

pub fn regular(direction: usize) -> f32 {
    if direction < 6 { STRAIGHT } else { DIAGONAL }
}

/// Le lien droit d'un cube parallèle à `axis` et partant du coin `from` (un bit par axe, celui
/// de `axis` à zéro) : son numéro, de 0 à 11.
pub fn side(axis: usize, from: usize) -> usize {
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    axis * 4 + (from >> u & 1) + 2 * (from >> v & 1)
}

/// Ce que chaque paire de coins échange, quand les liens droits de `cut` sont coupés.
///
/// Une diagonale passe s'il reste un chemin droit autour d'elle. Le long d'une paroi, elle est
/// remplacée par son reflet : sans cela, le son qui rase un mur serait ralenti.
pub fn links(cut: u16) -> [[f32; 8]; 8] {
    let mut out = [[0.0; 8]; 8];
    let mut add = |a: usize, b: usize, w: f32| {
        out[a][b] += w;
        out[b][a] += w;
    };
    let open = |a: usize, b: usize| {
        let axis = (a ^ b).trailing_zeros() as usize;
        cut >> side(axis, a & b) & 1 == 0
    };
    for a in 0..8usize {
        for b in (0..3).map(|i| a | 1 << i).filter(|b| *b != a) {
            if open(a, b) {
                add(a, b, STRAIGHT / 4.0);
            }
        }
    }
    for axis in 0..3 {
        let (u, v) = (1 << ((axis + 1) % 3), 1 << ((axis + 2) % 3));
        for base in [0, 1 << axis] {
            let [a, b, c, d] = [base, base | u, base | u | v, base | v];
            let round = [(a, b), (b, c), (c, d), (d, a)].map(|(x, y)| open(x, y));
            let share = DIAGONAL / 2.0;
            if round[0] && round[1] || round[2] && round[3] {
                add(a, c, share);
            }
            if round[0] && round[3] || round[1] && round[2] {
                add(b, d, share);
            }
            for (i, (x, y)) in [(a, b), (b, c), (c, d), (d, a)].into_iter().enumerate() {
                if round[i] && !round[(i + 1) % 4] && !round[(i + 3) % 4] {
                    add(x, y, share);
                }
            }
        }
    }
    out
}

/// La plus grande valeur propre d'un cube, rapportée à sa part de masse : sous `4 / λ²`, tout
/// assemblage de cubes est stable.
pub fn worst_eigenvalue(cut: u16) -> f64 {
    let w = links(cut);
    let mut m = [[0.0f64; 8]; 8];
    for a in 0..8 {
        for b in 0..8 {
            m[a][b] -= 8.0 * f64::from(w[a][b]);
            m[a][a] += 8.0 * f64::from(w[a][b]);
        }
    }
    // Jacobi : la matrice est symétrique.
    for _ in 0..30 {
        for p in 0..8 {
            for q in p + 1..8 {
                if m[p][q].abs() < 1e-14 {
                    continue;
                }
                let t = 0.5 * (2.0 * m[p][q]).atan2(m[q][q] - m[p][p]);
                let (s, c) = t.sin_cos();
                for k in 0..8 {
                    let (x, y) = (m[k][p], m[k][q]);
                    (m[k][p], m[k][q]) = (c * x - s * y, s * x + c * y);
                }
                for k in 0..8 {
                    let (x, y) = (m[p][k], m[q][k]);
                    (m[p][k], m[q][k]) = (c * x - s * y, s * x + c * y);
                }
            }
        }
    }
    (0..8).map(|i| m[i][i]).fold(0.0, f64::max)
}
