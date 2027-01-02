//! Commande `gll` : ce que contiennent des GLL, une ligne de JSON par fichier. Lancée par
//! `scripts/online.mjs`, qui l'écrit dans les manifests.

use grappe_acoustics::gll::{Gll, Model};
use serde::Serialize;
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Serialize)]
struct Content {
    models: Vec<Model>,
    bumpers: usize,
}

fn describe(path: &str) -> Result<String, String> {
    let gll = Gll::read(std::fs::read(path).map_err(|e| e.to_string())?)?;
    let content = Content { models: gll.models()?, bumpers: gll.bumpers() };
    serde_json::to_string(&content).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() {
        eprintln!("usage : gll <fichier.gll>…");
        return ExitCode::from(2);
    }
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get()).min(files.len());
    // Chacun prend le prochain que personne n'a pris.
    let work = || {
        let mine = std::iter::from_fn(|| Some(next.fetch_add(1, Ordering::Relaxed)).filter(|i| *i < files.len()));
        mine.map(|i| (i, describe(&files[i]))).collect::<Vec<_>>()
    };
    let mut all: Vec<_> = std::thread::scope(|s| {
        let running: Vec<_> = (0..workers).map(|_| s.spawn(work)).collect();
        running.into_iter().flat_map(|w| w.join().expect("un GLL a fait échouer la lecture")).collect()
    });
    all.sort_by_key(|(i, _)| *i);
    let mut failed = false;
    for (i, line) in all {
        match line {
            Ok(line) => println!("{line}"),
            Err(e) => {
                eprintln!("{} : {e}", files[i]);
                failed = true;
            }
        }
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
