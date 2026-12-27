//! Le moteur rend exactement la convolution attendue, et ne claque ni ne crie jamais.

use grappe_playback::engine::HEADROOM_DB;
use grappe_playback::limiter::{Limiter, CEILING};
use grappe_playback::reader::Reader;
use grappe_playback::{Engine, Frame, Mix, Room, Track, BLOCK};
use std::f64::consts::TAU;
use std::sync::Arc;

const RATE: u32 = 48_000;
const PLAY: Mix = Mix { playing: true, original: false, leveled: false, volume_db: 0.0 };

/// Ce que devient un son sage, à plein volume : la marge avant le limiteur.
fn plain() -> f32 {
    10f64.powf(-HEADROOM_DB / 20.0) as f32
}

/// Bruit reproductible, entre −1 et 1.
fn noise(n: usize, seed: u32, gain: f32) -> Vec<f32> {
    let mut x = seed;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            gain * (x as f32 / u32::MAX as f32 * 2.0 - 1.0)
        })
        .collect()
}

fn tone(hz: f64, rate: u32, seconds: f64, gain: f64) -> Vec<f32> {
    let n = (seconds * f64::from(rate)).round() as usize;
    (0..n).map(|i| (gain * (TAU * hz * i as f64 / f64::from(rate)).sin()) as f32).collect()
}

fn track(tracks: Vec<Vec<f32>>) -> Option<Arc<Track>> {
    Some(Arc::new(Track { sample_rate_hz: RATE, tracks }))
}

fn run(engine: &mut Engine, blocks: usize) -> Vec<Frame> {
    let mut out = Vec::new();
    for _ in 0..blocks {
        let mut block = [[0.0; 2]; BLOCK];
        engine.render(&mut block);
        out.extend(block);
    }
    out
}

fn biggest_step(out: &[Frame]) -> f32 {
    out.windows(2).flat_map(|w| [w[1][0] - w[0][0], w[1][1] - w[0][1]]).fold(0.0, |m, d| m.max(d.abs()))
}

#[test]
fn each_ear_gets_the_exact_convolution_of_each_channel() {
    let song = vec![noise(9000, 1, 0.2), noise(9000, 2, 0.2)];
    let gains = [[0.02, 0.01], [0.005, 0.03]];
    let rooms: Vec<[Vec<f32>; 2]> = gains.iter().enumerate()
        .map(|(c, g)| [noise(3000, 10 + c as u32, g[0]), noise(1700, 20 + c as u32, g[1])]).collect();
    let mut engine = Engine::new(RATE, 0.08);
    engine.set_mix(PLAY);
    engine.set_track(track(song.clone()));
    engine.set_room(Some(Arc::new(Room::new(&rooms, 0.0))));
    let out = run(&mut engine, 40);
    let ahead = 240 - 1;
    // Passés les fondus et la première boucle.
    for i in (10_000..20_000).step_by(37) {
        for ear in [0, 1] {
            let exact: f32 = (0..2).map(|c| {
                rooms[c][ear].iter().enumerate().map(|(k, h)| h * song[c][(i - ahead + 9000 - k) % 9000]).sum::<f32>()
            }).sum::<f32>() * plain();
            assert!((out[i][ear] - exact).abs() < 1e-5, "{i}, oreille {ear} : {} pour {exact}", out[i][ear]);
        }
    }
}

#[test]
fn a_song_is_brought_to_the_rate_of_the_card() {
    for (from, hz) in [(44_100, 1000.0), (44_100, 15_000.0), (96_000, 5000.0), (22_050, 3000.0)] {
        // Un nombre entier de périodes : la boucle ne s'entend pas.
        let song = Arc::new(Track { sample_rate_hz: from, tracks: vec![tone(hz, from, 0.5, 0.5)] });
        let mut out = vec![vec![0.0; 40_000]; 2];
        Reader::new(song, RATE).unwrap().add_to(&mut out, &[1.0; 40_000]);
        let exact = tone(hz, RATE, 40_000.0 / f64::from(RATE), 0.5);
        let worst = out[0].iter().zip(&exact).fold(0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(worst < 2e-4, "{from} Hz, {hz} Hz : écart {worst}");
        assert_eq!(out[0], out[1], "une seule voie va dans les deux canaux");
    }
    // Ce que la carte ne peut pas rendre ne se replie pas dans l'audible.
    let high = Arc::new(Track { sample_rate_hz: 96_000, tracks: vec![tone(30_000.0, 96_000, 0.5, 0.5)] });
    let mut out = vec![vec![0.0; 20_000]];
    Reader::new(high, RATE).unwrap().add_to(&mut out, &[1.0; 20_000]);
    assert!(out[0].iter().all(|v| v.abs() < 1e-3));
    let empty = Arc::new(Track { sample_rate_hz: RATE, tracks: vec![Vec::new()] });
    assert!(Reader::new(empty, RATE).is_none());
}

#[test]
fn nothing_clicks_whatever_changes() {
    let flat = |gain: f32| Arc::new(Room::new(&[[vec![gain], vec![gain]], [vec![0.0], vec![0.0]]], 0.0));
    let song = |hz: f64| track(vec![tone(hz, RATE, 1.0, 0.3)]);
    let mut engine = Engine::new(RATE, 0.0);
    engine.set_track(song(100.0));
    engine.set_room(Some(flat(1.0)));
    engine.set_mix(PLAY);
    let mut out = Vec::new();
    for i in 0..200 {
        match i % 10 {
            0 => engine.set_room(Some(flat(if i % 20 == 0 { 0.3 } else { 1.0 }))),
            2 => engine.set_mix(Mix { volume_db: -12.0, ..PLAY }),
            3 => engine.set_mix(Mix { original: true, ..PLAY }),
            4 => engine.set_mix(Mix { leveled: true, ..PLAY }),
            5 => engine.set_mix(Mix { playing: false, ..PLAY }),
            7 => engine.set_mix(PLAY),
            8 => engine.set_track(song(if i % 20 == 8 { 130.0 } else { 100.0 })),
            9 => engine.set_room(None),
            _ => {}
        }
        out.extend(run(&mut engine, 1 + i % 3));
    }
    // Un 130 Hz à 0,3 avance de 0,005 par échantillon.
    assert!(biggest_step(&out) < 0.012, "saut de {}", biggest_step(&out));
    assert!(out.iter().any(|f| f[0].abs() > 0.2), "et ça joue");
}

#[test]
fn going_from_a_loud_place_to_a_faint_one_never_bursts() {
    let place = |db: f64| {
        let gain = 10f64.powf(db / 20.0) as f32;
        Arc::new(Room::new(&[[vec![gain], vec![gain]], [vec![0.0], vec![0.0]]], db))
    };
    let mut engine = Engine::new(RATE, 0.0);
    engine.set_track(track(vec![tone(200.0, RATE, 1.0, 0.1)]));
    engine.set_mix(Mix { leveled: true, ..PLAY });
    engine.set_room(Some(place(10.0)));
    run(&mut engine, 30);
    engine.set_room(Some(place(-10.0)));
    let peak = run(&mut engine, 30).iter().fold(0f32, |m, f| m.max(f[0].abs()));
    assert!((0.09..0.105).contains(&(peak / plain())), "crête {peak}");
}

#[test]
fn a_pause_stops_the_song_and_resumes_where_it_was() {
    let mut engine = Engine::new(RATE, 0.0);
    engine.set_track(track(vec![noise(48_000, 5, 0.3)]));
    engine.set_mix(Mix { original: true, ..PLAY });
    run(&mut engine, 10);
    engine.set_mix(Mix { original: true, playing: false, ..PLAY });
    run(&mut engine, 5);
    assert!(engine.is_still());
    assert!(run(&mut engine, 5).iter().all(|f| *f == [0.0; 2]));
    engine.set_mix(Mix { original: true, ..PLAY });
    assert!(run(&mut engine, 5).iter().any(|f| f[0] != 0.0));
}

#[test]
fn nothing_leaves_above_the_ceiling() {
    for bad in [1.0, 50.0, 1e30, f32::INFINITY, f32::NAN] {
        let mut limiter = Limiter::new(RATE);
        let out: Vec<Frame> = tone(300.0, RATE, 0.5, 3.0).iter().enumerate()
            .map(|(i, v)| limiter.next([if i % 5000 == 77 { bad } else { *v }, v * 0.5])).collect();
        assert!(out.iter().flatten().all(|v| v.abs() <= CEILING));
        // Les deux oreilles gardent leur rapport.
        assert!(out.iter().enumerate().filter(|(i, _)| i % 5000 > 400).all(|(_, f)| (f[0] * 0.5 - f[1]).abs() < 1e-3));
    }
    // Un signal sage passe intact.
    let mut limiter = Limiter::new(RATE);
    let calm = tone(300.0, RATE, 0.2, 0.5);
    let out: Vec<Frame> = calm.iter().map(|v| limiter.next([*v; 2])).collect();
    assert!(calm.iter().zip(&out[239..]).all(|(a, b)| (a - b[0]).abs() < 1e-6));

    // Et une réponse folle ou un morceau abîmé non plus.
    let mut engine = Engine::new(RATE, 0.0);
    engine.set_track(track(vec![vec![f32::NAN, 1e20, -1e20, 0.5]]));
    engine.set_mix(PLAY);
    engine.set_room(Some(Arc::new(Room::new(&[[vec![1e4], vec![1e4]]], -300.0))));
    assert!(run(&mut engine, 20).iter().flatten().all(|v| v.abs() <= CEILING));
}

#[test]
fn it_runs_far_faster_than_the_music() {
    let long = noise(131_072, 3, 0.001);
    let room = || Arc::new(Room::new(&[[long.clone(), long.clone()], [long.clone(), long.clone()]], 0.0));
    let mut engine = Engine::new(RATE, 0.08);
    engine.set_track(Some(Arc::new(Track { sample_rate_hz: 44_100, tracks: vec![noise(44_100, 1, 0.3), noise(44_100, 2, 0.3)] })));
    engine.set_mix(PLAY);
    engine.set_room(Some(room()));
    let start = std::time::Instant::now();
    let blocks = 5 * RATE as usize / BLOCK;
    run(&mut engine, blocks);
    let share = start.elapsed().as_secs_f64() / 5.0;
    println!("pire réponse, 2,7 s : {:.1} % du temps réel", 100.0 * share);
    assert!(share < 0.5, "{share}");
}

#[test]
fn a_jump_lands_where_asked_without_a_click() {
    // Une rampe : chaque échantillon dit où on en est.
    let ramp: Vec<f32> = (0..96_000).map(|i| i as f32 / 96_000.0 * 0.6).collect();
    let dry = Mix { original: true, ..PLAY };
    let mut engine = Engine::new(RATE, 0.0);
    engine.set_track(track(vec![ramp]));
    engine.set_mix(dry);
    run(&mut engine, 10);
    engine.seek(1.5);
    let out = run(&mut engine, 10);
    // 20 ms de fondu entre 0,03 et 0,45.
    assert!(biggest_step(&out) < 0.002, "saut de {}", biggest_step(&out));
    let expected = (1.5 * 48_000.0 + 10.0 * BLOCK as f64 - 240.0) / 96_000.0 * 0.6;
    assert!((f64::from(out.last().unwrap()[0] / plain()) - expected).abs() < 1e-3);
    assert!((engine.position_s() - 1.5 - 10.0 * BLOCK as f64 / 48_000.0).abs() < 1e-3);

    // En pause : on se place, rien ne sort, et la reprise n'a aucun reste d'avant.
    engine.set_mix(Mix { playing: false, ..dry });
    run(&mut engine, 5);
    for s in [0.2, 1.9, 0.5] {
        engine.seek(s);
    }
    assert!(run(&mut engine, 3).iter().all(|f| *f == [0.0; 2]) && engine.position_s() == 0.5);
    engine.set_mix(dry);
    let out = run(&mut engine, 5);
    assert!(out.iter().all(|f| f[0] < 0.2), "le passage d'avant ne revient pas");

    engine.seek(1e9);
    assert!(engine.position_s() < 2.0);
    engine.seek(-3.0);
    assert_eq!(engine.position_s(), 0.0);
    Engine::new(RATE, 0.0).seek(1.0);
}
