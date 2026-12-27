//! Un morceau se lit dans les quatre formats, et reste hors du projet qui s'en sert.

use grappe_core::equipment::{Equipment, Needs};
use grappe_core::project::{read, write};
use grappe_core::scene::Scene;
use grappe_core::sound::{decode, Sound};
use std::io::Cursor;

/// WAV 16 bits : la voie gauche à 0,5, les autres muettes.
fn wav(frames: usize, channels: u16) -> Vec<u8> {
    let data = frames as u32 * u32::from(channels) * 2;
    let mut out = [b"RIFF".as_slice(), &(36 + data).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes()].concat();
    out.extend([1u16, channels].iter().flat_map(|v| v.to_le_bytes()));
    out.extend([48_000u32, 48_000 * u32::from(channels) * 2].iter().flat_map(|v| v.to_le_bytes()));
    out.extend([channels * 2, 16].iter().flat_map(|v| v.to_le_bytes()));
    out.extend([b"data".as_slice(), &data.to_le_bytes()].concat());
    for _ in 0..frames {
        (0..channels).for_each(|c| out.extend((if c == 0 { 16_384i16 } else { 0 }).to_le_bytes()));
    }
    out
}

#[test]
fn a_wav_is_read_whole_and_keeps_its_two_channels() {
    let sound = decode(wav(4800, 2)).unwrap();
    assert_eq!((sound.sample_rate_hz, sound.channels, sound.frames()), (48_000, 2, 4800));
    let [left, right] = &sound.tracks[..] else { panic!("deux voies") };
    assert!(left.iter().all(|v| (v - 0.5).abs() < 1e-4) && right.iter().all(|v| *v == 0.0));
    // Une seule voie reste seule ; au-delà de deux, c'est leur moyenne.
    assert_eq!(decode(wav(100, 1)).unwrap().tracks.len(), 1);
    let four = decode(wav(100, 4)).unwrap();
    assert!(four.tracks.len() == 1 && four.tracks[0].iter().all(|v| (v - 0.125).abs() < 1e-4));
    let sheet = Sound::read("Voix", "WAV", &wav(4800, 2)).unwrap();
    assert_eq!((sheet.format.as_str(), sheet.duration_s), ("wav", 0.1));
    sheet.check().unwrap();
}

/// Même la, 440 Hz à −6 dBFS sur la gauche seule.
#[test]
fn aiff_flac_and_mp3_hold_the_same_note() {
    let files = [
        include_bytes!("data/la-440.aiff").as_slice(),
        include_bytes!("data/la-440.flac"),
        include_bytes!("data/la-440.mp3"),
    ];
    for (file, seconds) in files.into_iter().zip([0.1, 0.1, 0.5]) {
        let sound = decode(file.to_vec()).unwrap();
        let rate = f64::from(sound.sample_rate_hz);
        assert!((sound.frames() as f64 / rate - seconds).abs() < 0.08, "{} échantillons", sound.frames());
        // Loin des bords, que l'encodeur arrondit.
        let middle = &sound.tracks[0][sound.frames() / 4..sound.frames() * 3 / 4];
        let peak = middle.iter().fold(0f32, |a, v| a.max(v.abs()));
        assert!((peak - 0.488).abs() < 0.06, "crête {peak}");
        let crossings = middle.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        let hz = crossings as f64 * rate / middle.len() as f64;
        assert!((hz - 440.0).abs() < 25.0, "{hz} Hz");
    }
}

#[test]
fn what_is_not_a_sound_is_refused() {
    assert!(decode(b"une simple note de texte".repeat(50)).is_err());
    assert!(decode(wav(0, 1)).is_err());
}

fn scene() -> Scene {
    serde_json::from_value(serde_json::json!({
        "id": "s", "name": "p", "surfaces": [], "arrays": [],
        "atmosphere": {"temperatureC": 20.0, "humidityPct": 50.0, "pressureKpa": 101.325},
    }))
    .unwrap()
}

#[test]
fn a_project_names_its_sounds_without_taking_their_files() {
    let files = [wav(100, 1), wav(200, 1)];
    let sheets: Vec<Sound> = files.iter().map(|f| Sound::read("Morceau", "wav", f).unwrap()).collect();
    let library = Equipment { sounds: sheets.clone(), ..Default::default() };

    // Une scène d'avant n'en a pas.
    let mut scene = scene();
    assert!(scene.sounds.is_empty());
    scene.sounds.push(sheets[0].id.clone());
    scene.equipment.complete(&Needs::of(&scene), &library, |_| Ok(None)).unwrap();
    assert_eq!(scene.equipment.sounds, sheets[..1]);

    let mut archive = Cursor::new(Vec::new());
    write(&mut archive, &scene, |hash| panic!("{hash} ne part pas")).unwrap();
    let opened = |archive: Cursor<Vec<u8>>| {
        let mut kept = Vec::new();
        let scene = read(archive, "p", |hash, bytes| {
            kept.push((hash.to_string(), bytes.to_vec()));
            Ok(())
        });
        (scene.unwrap(), kept)
    };
    assert_eq!(opened(archive.clone()), (scene.clone(), Vec::new()));

    // Un projet d'avant emportait le fichier : il se retrouve à l'ouverture.
    let mut before = zip::ZipWriter::new_append(archive).unwrap();
    before.start_file(format!("files/{}", sheets[0].id), zip::write::SimpleFileOptions::default()).unwrap();
    std::io::Write::write_all(&mut before, &files[0]).unwrap();
    assert_eq!(opened(before.finish().unwrap()), (scene.clone(), vec![(sheets[0].id.clone(), files[0].clone())]));

    // Retiré, il n'est plus cité, même si la bibliothèque ne l'a pas.
    scene.sounds.clear();
    scene.equipment.prune(&Needs::of(&scene), &Equipment::default());
    assert!(scene.equipment.sounds.is_empty());
}

#[test]
fn a_project_from_before_the_matrix_is_mono() {
    use grappe_acoustics::{Channel, Matrix, Feed};
    let mut old = serde_json::json!({
        "id": "a", "name": "a", "clusterId": "c", "x": 0.0, "y": 0.0, "bumperHeight": null,
        "azimuthDeg": 0.0, "gainDb": 0.0, "enabled": true,
    });
    let read = |v: &serde_json::Value| serde_json::from_value::<grappe_core::scene::PlacedArray>(v.clone()).unwrap();
    assert_eq!(read(&old).matrix, Matrix::default());
    old["matrix"] = serde_json::json!([{"channel": "R", "gainDb": -3.0}]);
    assert_eq!(read(&old).matrix, Matrix(vec![Feed { channel: Channel::R, gain_db: -3.0 }]));
    // Aucun canal : coupée, et non mono.
    old["matrix"] = serde_json::json!([]);
    assert_eq!(read(&old).matrix.gains(), [0.0, 0.0]);
}
