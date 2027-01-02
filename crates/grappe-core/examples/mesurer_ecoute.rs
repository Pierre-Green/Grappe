//! Mesure ce qu'on entendrait dans un projet, sans rien jouer ni rien écrire :
//!
//! ```text
//! cargo run -p grappe-core --example mesurer_ecoute -- "projects/Scene Example.grappe" 10,-18 20,0
//! ```
//!
//! Chaque place est `x,y`, posée à hauteur d'oreille sur la première zone de public.

use grappe_acoustics::hearing::{arrivals, interaural};
use grappe_acoustics::scene::SurfaceRole;
use grappe_acoustics::{autofilter, listen, BalloonLibrary, Balloons, Directivity, Output};
use grappe_core::prediction::{resolve, PredictionContext};
use grappe_core::project;
use grappe_loudspeaker::set::Reader;
use grappe_rigging::settings::Settings;
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

const RATE: u32 = 48_000;
const BANDS_HZ: [f64; 7] = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, places @ ..] = &args[..] else { return Err("le projet, puis des places x,y".into()) };
    let mut files = HashMap::new();
    let source = std::fs::File::open(path).map_err(|e| format!("{path} : {e}"))?;
    let scene = project::read(source, "mesure", |hash, bytes| {
        files.insert(hash.to_string(), bytes.to_vec());
        Ok(())
    })?;
    let own = &scene.equipment;

    // Le ballon de chaque enceinte, refait à partir de sa fiche et de ses relevés.
    let mut balloons = BalloonLibrary::default();
    for subject in own.subjects() {
        let folder = own.folder(subject.id());
        let data = folder.map_or_else(|| subject.new_data(), |f| f.data.clone());
        let (_, grain) = subject.make_balloon(&data, |set| {
            let bytes = folder.and_then(|f| files.get(f.sets.get(&set.id)?)).ok_or("un relevé manque")?;
            let mut file = Reader::open(Cursor::new(bytes))?;
            file.for_balloon(set)
        })?;
        balloons.speakers.insert(subject.id().into(), Balloons { imported: None, made: Arc::new(Directivity::read(&grain)?) });
    }
    // Le sol seulement : les modèles 3D restent dans le fichier du projet.
    let shapes = Default::default();
    let context = PredictionContext {
        clusters: &scene.clusters, speakers: &own.speakers, bumpers: &own.bumpers, bumper_bars: &own.bumper_bars,
        settings: &Settings::default(), targets: &own.targets, cabinets: &own.cabinets, balloons: &balloons,
        materials: &own.materials, shapes: &shapes, waves: None,
    };
    let sound = resolve(&scene, &context).sound;
    let filters = if scene.autofilter.enabled { Some(autofilter::compute(&sound)?.filters) } else { None };
    let floor = scene.surfaces.iter().find(|s| s.role == SurfaceRole::Audience && s.enabled).ok_or("aucun public")?;

    for place in places {
        let (x, y) = place.split_once(',').ok_or("une place s'écrit x,y")?;
        let [x, y] = [x, y].map(|v| v.trim().parse::<f64>().map_err(|e| format!("{place} : {e}")));
        let (x, y) = (x?, y?);
        let z = floor.z + floor.ear_height + (x - floor.x) * floor.incline_deg.to_radians().tan();
        let point = [x, y, z].into();
        println!("\n=== x {x} · y {y} · z {z:.1} m");
        let all = arrivals(&sound, point, filters.as_ref())?;
        let loudest = all.iter().map(|a| a.level_db).fold(f64::NEG_INFINITY, f64::max);
        println!("{:<20} {:>8} {:>8} {:>8} {:>8}  L / R", "arrivée", "ms", "dB", "azimut", "élév.");
        for a in &all {
            let name = sound.arrays.iter().chain(&sound.cabinets).find(|s| s.id == a.id).map_or(a.id, |s| s.name);
            println!("{name:<20} {:>8.1} {:>8.1} {:>8.0} {:>8.0}  {:.2} / {:.2}", a.delay_s * 1000.0, a.level_db - loudest, a.azimuth_deg, a.elevation_deg, a.sends[0].abs(), a.sends[1].abs());
        }
        for (head, output) in [("tête mesurée", Output::Headphones), ("sphère", Output::Sphere)] {
        let start = std::time::Instant::now();
        let heard = listen(&sound, point, output, filters.as_ref(), RATE)?;
        let crest = heard.channels.iter().flat_map(|c| &c.ears).map(|e| e.iter().map(|v| v.abs()).sum::<f32>()).fold(0.0, f32::max);
        println!("-- {head} : {:+.1} dB / moyenne du public, {} ms de calcul, au pire {:+.1} dB de crête", heard.relative_db, start.elapsed().as_millis(), 20.0 * crest.log10());
        let mixed = [0, 1].map(|ear| {
            let mut sum = vec![0.0; heard.channels[0].ears[ear].len()];
            heard.channels.iter().for_each(|c| sum.iter_mut().zip(&c.ears[ear]).for_each(|(s, v)| *s += v));
            sum
        });
        let signals = heard.channels.iter().map(|c| (format!("{:?} seul", c.channel), &c.ears)).chain([("au centre".into(), &mixed)]);
        for (name, ears) in signals {
            print!("{name:<10}");
            for band in BANDS_HZ {
                match interaural(ears, RATE, band) {
                    Some(i) => print!(" | {:>5.0} µs {:>5.1} dB {:.2}", i.itd_s * 1e6, i.ild_db, i.iacc),
                    None => print!(" | rien"),
                }
            }
            println!();
        }
        }
    }
    println!("\nBandes : {BANDS_HZ:?} Hz. Retard et niveau : positifs si la gauche est en avance ou plus forte ; puis IACC.");
    Ok(())
}
