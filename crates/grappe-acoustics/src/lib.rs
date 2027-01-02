//! Prédiction acoustique 3D : champ direct et premières réflexions des grappes et des
//! enceintes posées, sur les surfaces d'une scène. Un module par responsabilité :
//!
//! - `air` : célérité et absorption atmosphérique (ISO 9613-1) ;
//! - `sheet` : ce qu'une fiche dit du rayonnement d'une enceinte ;
//! - `material` : de quoi sont faits le sol et les objets ;
//! - `reflection` : ce qu'ils renvoient, et par où ;
//! - `scene` : la scène à calculer, où tout est déjà posé (`SoundScene`) ;
//! - `source` : une enceinte posée et ce que rayonnent ses ballons ;
//! - `subs` : les montages de subs, et ce que chaque caisse y reçoit ;
//! - `field` : la somme de tout ce qui joue, en un point et dans une bande ;
//! - `fir` : la synthèse d'un FIR à phase linéaire et sa réponse réelle ;
//! - `autofilter` : l'atténuation de chaque boîte, sous plafonds de zone ;
//! - `target` : les courbes cibles et leur déclinaison dans le public ;
//! - `gains` : le gain de chaque source pour rejoindre la cible dans sa zone ;
//! - `model` : le rayonnement exact d'une fiche, dont on tire son ballon ;
//! - `measured` : les relevés d'une enceinte, qui corrigent ce modèle ;
//! - `low` : le grave d'une enceinte à guide, relevé à part avec sa phase ;
//! - `peq` : les filtres paramétriques qui suivent une courbe ;
//! - `predict` : cartes, coupe et réponse en un point ;
//! - `listening` : la réponse impulsionnelle en un point, pour l'écouter ;
//! - `output` : casque ou haut-parleurs, et ce que chacun reçoit d'une direction ;
//! - `hrtf` : l'effet d'une tête mesurée sur chaque oreille ;
//! - `head` : le même, simplifié en sphère ;
//! - `hearing` : ce que les deux oreilles reçoivent, en chiffres ;
//! - `wst` : les critères de line source ;
//! - `balloons` : le rayonnement tiré des ballons complexes d'un `.grain` ;
//! - `gll` : lire un fichier GLL d'EASE et en tirer un `.grain`.
//!
//! Ce crate ne connaît ni la statique, ni les fichiers projet : l'appelant lui donne la
//! position de chaque enceinte.
//!
//! **Repère de la scène**, en mètres : `x` vers le public, `y` vers la gauche
//! vue depuis la scène, `z` vers le haut, sol à `z = 0`.
//!
//! **Ce que le calcul ne fait pas** : ni réverbération, ni diffraction, ni masquage
//! du son direct par un obstacle. Les niveaux sont relatifs, faute de sensibilité mesurée.

pub mod air;
pub mod autofilter;
pub mod balloons;
mod field;
pub mod fir;
pub mod gains;
pub mod gll;
pub mod low;
mod head;
mod hrtf;
pub mod hearing;
pub mod listening;
pub mod material;
pub mod matrix;
pub mod model;
pub mod output;
pub mod measured;
pub mod peq;
pub mod predict;
pub mod reflection;
pub mod scene;
pub mod sheet;
pub mod source;
pub mod subs;
pub mod target;
pub mod waves;
pub mod wst;

pub use autofilter::{AutofilterResult, FilterSet};
pub use balloons::Directivity;
pub use field::BandSelection;
pub use gains::{GainProposal, GainStatus};
pub use listening::{listen, Listening};
pub use material::Material;
pub use matrix::{Channel, Feed, Matrix};
pub use output::Output;
pub use low::Low;
pub use measured::Measured;
pub use predict::{point_response, predict, LevelMaps, PointResponse};
pub use reflection::Reflections;
pub use scene::SoundScene;
pub use source::{BalloonLibrary, Balloons};
pub use target::TargetGroup;
