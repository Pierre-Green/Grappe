//! Fabrique les dossiers livrés avec les deux SA303 à partir des simulations de
//! leurs guides :
//!
//! ```text
//! cargo run -p grappe-core --example ship_guide_simulations -- ../../Acoustics/Simulations src-tauri/assets
//! ```

use grappe_core::speaker::SpeakerModel;
use grappe_core::view::Subject;
use grappe_loudspeaker::import::{read_batch, Angle, AngleSystem, Placement};
use grappe_loudspeaker::{Level, Mesh, MeasurementSet, Symmetry};
use std::path::Path;

/// Le coaxial prend le relais du grave vers 400 Hz.
const FROM_HZ: f64 = 400.0;

struct Ship {
    file: &'static str,
    id: &'static str,
    name: &'static str,
    roll: f64,
    symmetry: Symmetry,
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [simulations, assets] = &args[..] else { return Err("dossier des simulations, puis dossier des assets".into()) };
    let vertical = |file, id, name| Ship { file, id, name, roll: 90.0, symmetry: Symmetry::TopBottom };
    let horizontal = |name| Ship {
        file: "wg_isophase_horizontal_vacs.txt",
        id: "guide-isophase-horizontal",
        name,
        roll: 0.0,
        symmetry: Symmetry::LeftRight,
    };
    let speakers = [
        ("sa303-isophase", [
            vertical("wg_isophase_vacs_ampphase.txt", "guide-isophase-vertical", "Verticale, guide isophase simulé"),
            horizontal("Horizontale, guide isophase simulé"),
        ]),
        ("sa303-cca", [
            // Tirée de `20deg.vacs` et ramenée à l'axe. `wg_20deg_vacs_ampphase.txt`
            // ne l'est pas : son niveau à 10,35° contient la montée de l'axe.
            vertical("wg_20deg_vertical_vacs.txt", "guide-20deg-vertical", "Verticale, guide 20° simulé"),
            // En attendant celle du 20° : le pavillon qui fait l'horizontale est le même.
            horizontal("Horizontale, reprise de l'isophase"),
        ]),
    ];
    let text = |e: std::io::Error| e.to_string();
    for (speaker, ships) in speakers {
        let sheet = std::fs::read_to_string(Path::new(assets).join("speakers").join(format!("{speaker}.json"))).map_err(text)?;
        let sheet: SpeakerModel = serde_json::from_str(&sheet).map_err(|e| e.to_string())?;
        let mut data = Subject::Speaker(&sheet).new_data();
        // Le même pour les deux : seul le guide change, à l'intérieur. Fichier en
        // mètres, y en haut, posé sur un flanc ; cette pose centre ses trous
        // d'accastillage sur ceux de la fiche.
        data.mesh = Some(Mesh {
            file: "sa303-2.glb".into(),
            unit_mm: 1000.0,
            rotation_deg: [90.0, 0.0, 0.0],
            offset_mm: [350.0, 600.0, 0.0],
        });
        let folder = Path::new(assets).join("speaker-data").join(speaker);
        std::fs::create_dir_all(folder.join("measurements")).map_err(text)?;
        for ship in ships {
            let batch = read_batch(&[ship.file.to_string()], |_| std::fs::read(Path::new(simulations).join(ship.file)).map_err(text))?;
            let (band_hz, has_phase) = (batch.band_hz(), batch.has_phase());
            // Le nom du fichier contient aussi des nombres : l'import sait lequel est l'angle.
            let Placement::Names { angles: [off_axis, _], .. } = batch.guess() else { unreachable!("lu dans les noms") };
            let placement = Placement::Names {
                system: AngleSystem::OffAxisRotation,
                angles: [off_axis, Angle::Fixed { deg: ship.roll }],
                distance_m: 1.0,
            };
            let set = batch.into_set(&placement)?;
            data.measurements.push(MeasurementSet {
                id: ship.id.into(),
                name: ship.name.into(),
                origin_id: data.origins[0].id.clone(),
                level: Level::Relative,
                way: "Aigu".into(),
                symmetry: ship.symmetry,
                prediction_hz: Some([FROM_HZ, band_hz[1]]),
                far_field: true,
                axis: None,
                simulated: false,
                source: ship.file.into(),
                positions: set.mics.len(),
                band_hz,
                has_phase,
            });
            let mut bytes = Vec::new();
            set.write(&mut bytes)?;
            std::fs::write(folder.join("measurements").join(format!("{}.set", ship.id)), bytes).map_err(text)?;
            println!("{speaker}, {} : {} positions, {:.0} à {:.0} Hz", ship.name, set.mics.len(), band_hz[0], band_hz[1]);
        }
        data.check()?;
        let json = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
        std::fs::write(folder.join("speaker.json"), json).map_err(text)?;
    }
    Ok(())
}
