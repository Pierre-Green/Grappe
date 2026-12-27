//! Vitesse du format de relevé, sur des mesures fabriquées :
//! `cargo run --release --example set_speed`.

use grappe_loudspeaker::directivity::directivity;
use grappe_loudspeaker::import::read_batch;
use grappe_loudspeaker::response::complex;
use grappe_loudspeaker::set::{Reader, Set};
use grappe_loudspeaker::{Mic, Symmetry};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::time::Instant;

fn timed<T>(what: &str, run: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = run();
    println!("  {what:<44} {:>9.2} ms", start.elapsed().as_secs_f64() * 1000.0);
    out
}

fn main() {
    let path = std::env::temp_dir().join("set-speed.set");
    // FFT de 8 192 points à 48 kHz.
    let hz: Vec<f32> = (1..=4096).map(|i| i as f32 * 48_000.0 / 8192.0).collect();
    for (name, rolls, symmetry) in
        [("quart de sphère, pas de 2°", 46, Symmetry::Quarter), ("sphère complète, pas de 2°", 180, Symmetry::None)]
    {
        let mics: Vec<Mic> = (0..=90)
            .flat_map(|p| (0..rolls).map(move |r| Mic::new(f64::from(p) * 2.0, f64::from(r) * 2.0, 2.0)))
            .collect();
        println!("{name} : {} positions x {} fréquences", mics.len(), hz.len());
        let spectrum = mics
            .iter()
            .flat_map(|m| hz.iter().map(|f| complex(90.0 - m.plateau_deg * f64::from(*f) / 1e5, f64::from(*f) / 50.0)))
            .collect();
        let set = Set { frequencies_hz: hz.clone(), mics, has_phase: true, spectrum };
        timed("écrire", || {
            let mut file = BufWriter::new(File::create(&path).unwrap());
            set.write(&mut file).unwrap();
            file.flush().unwrap();
        });
        println!("  {:<44} {:>9.1} Mo", "fichier", std::fs::metadata(&path).unwrap().len() as f64 / 1e6);
        let mut reader = timed("ouvrir", || Reader::open(File::open(&path).unwrap()).unwrap());
        let levels = timed("lire tous les niveaux au 1/24", || reader.levels().unwrap());
        println!("  {:<44} {:>9.1} Mo", "niveaux gardés en mémoire", levels.db.len() as f64 * 4.0 / 1e6);
        let third = timed("simplifier en 1/3 d'octave", || levels.simplified(3).unwrap());
        timed("forme du ballon, coupes, ouvertures", || directivity(set.mics.clone(), &third, symmetry));
        timed("lire et simplifier une courbe", || reader.response(1234, true).unwrap());
    }

    let files: Vec<(String, String)> = (0..=90)
        .flat_map(|p| (0..46).map(move |r| (p * 2, r * 2)))
        .map(|(p, r)| {
            let mut text = String::new();
            for i in 1..=480 {
                writeln!(text, "{:.3}\t{:.3}\t{:.2}", 20.0 * 2f64.powf(f64::from(i) / 48.0), 90.0 - f64::from(p) / 10.0, r).unwrap();
            }
            (format!("grave_P{p}_R{r}.frd"), text)
        })
        .collect();
    let names: Vec<String> = files.iter().map(|f| f.0.clone()).collect();
    println!("import de {} fichiers FRD de 480 lignes (hors lecture disque)", files.len());
    let batch = timed("décoder", || read_batch(&names, |i| Ok(files[i].1.clone().into_bytes())).unwrap());
    println!("  {:?}", batch.arrange(&batch.guess()).unwrap());
    std::fs::remove_file(path).unwrap();
}
