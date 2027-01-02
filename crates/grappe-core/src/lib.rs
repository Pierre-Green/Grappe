//! Les données de Grappe : les pièces, les projets et leurs fichiers.
//!
//! Chaque domaine a son crate, qui marche sans les autres : `grappe-rigging` (géométrie et
//! statique), `grappe-acoustics` (prédiction et réglage), `grappe-loudspeaker` (relevés),
//! `grappe-measure` (banc de mesure). Celui-ci les réunit, et rien d'autre ne le fait :
//!
//! - `speaker`, `cabinet`, `equipment` : les fiches complètes et le matériel d'un projet ;
//! - `scene`, `project`, `parts` : le document, le fichier `.grappe`, le fichier `.grain` ;
//! - `sound` : les morceaux à écouter dans la salle ;
//! - `prediction` : pose les grappes calculées par la statique dans la scène sonore ;
//! - `view` : une enceinte en 3D, prête à dessiner ;
//! - `balloons` : le ballon de chaque enceinte, fabriqué quand il manque ;
//! - `blank` : une pièce neuve, aux cotes de départ.

pub mod balloons;
pub mod blank;
pub mod cabinet;
pub mod equipment;
pub mod layers;
pub mod parts;
pub mod prediction;
pub mod project;
pub mod scene;
pub mod shape;
pub mod sound;
pub mod speaker;
pub mod view;
