//! Le format Grain : lire, écrire et valider un fichier `.grain`.
//!
//! `docs/grain/spec-0.1.md` le décrit, `docs/grain/schemas` en fixe la structure. Un
//! `.grain` vient d'inconnus : rien n'est rendu avant que toute l'archive soit
//! vérifiée, et aucun de ses noms ne devient un chemin du disque.

mod archive;
mod check;
mod json;
pub mod npy;
mod pack;
mod path;
mod schema;

pub use archive::{Grain, Limits};
pub use check::{check, Finding, Severity};
pub use pack::{assemble, pack};

pub const GRAIN_VERSION: &str = "0.1.0";

fn hex(digest: impl AsRef<[u8]>) -> String {
    digest.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}
