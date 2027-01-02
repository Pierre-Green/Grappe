//! Le grave, calculé comme une onde : il contourne les murs, fait résonner une salle, et passe
//! à travers une bâche.
//!
//! **Méthode.** L'air est une grille de points ; à chaque pas de temps, chacun suit ses 18 plus
//! proches voisins (différences finies, schéma « interpolé isotrope » de Kowalczyk et van
//! Walstijn, 2011). Toutes les enceintes jouent ensemble une impulsion ; on en tire, par
//! transformée de Fourier, la pression à chaque fréquence demandée.
//!
//! **Décalage de phase.** Sur une grille, l'onde va un peu trop lentement. Avec ce schéma, elle
//! le fait presque pareil dans toutes les directions : il suffit alors de lire chaque fréquence
//! là où la grille l'a déplacée (`dispersion`).
//!
//! **Parois** (`grid`). Une paroi coupe les liens entre les points qu'elle sépare ; son épaisseur
//! ne compte pas. Elle absorbe selon son admittance, et laisse passer selon sa masse.
//!
//! **Bords** (`layer`). Dehors, le son doit partir sans revenir : une couche l'éteint peu à peu.
//!
//! **Stabilité.** La grille est un graphe, et chaque cube de huit points respecte à lui seul la
//! limite de stabilité, quels que soient les liens coupés (`cube`, testé sur tous les cas). Les
//! pertes ne font que retirer de l'énergie : aucune géométrie ne peut faire diverger le calcul.
//!
//! Deux moteurs rendent le même résultat : `gpu` (wgpu) et `cpu`.

mod cpu;
mod cube;
mod dispersion;
mod gpu;
mod grid;
mod layer;
mod loss;
mod plan;

pub use cube::worst_eigenvalue;
pub use plan::{solve, Engine, Mesh, Problem, Skin, Source, Waves, CANCELLED};
