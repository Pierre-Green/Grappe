//! Un GLL inventé, écrit ici de bout en bout, puis relu : le ballon obtenu doit rendre le
//! champ de points sources connus. Aucun fichier de constructeur n'est dans le dépôt.

use glam::DVec3;
use grappe_acoustics::gll::Gll;
use grappe_acoustics::source::{Balloons, Pattern, PlacedSource, Radiator};
use grappe_acoustics::Directivity;
use num_complex::Complex64;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

const SPEED: f64 = 343.2;
const LINES: usize = 241;

fn hz(i: usize) -> f64 {
    1000.0 * 2f64.powf(i as f64 / 24.0 - 5.5)
}

fn chunk(content: &[u8]) -> Vec<u8> {
    [&(content.len() as u32 + 8).to_le_bytes(), &[0; 4], content].concat()
}
fn list(items: &[Vec<u8>]) -> Vec<u8> {
    chunk(&[&(items.len() as u32).to_le_bytes()[..], &items.concat()].concat())
}
fn text(t: &str) -> Vec<u8> {
    [&(t.len() as u16).to_le_bytes(), t.as_bytes()].concat()
}
fn doubles(all: &[f64]) -> Vec<u8> {
    all.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Les écarts, par huit, sur juste assez de bits.
fn packed(values: &[i64]) -> Vec<u8> {
    let mut bits: Vec<bool> = Vec::new();
    let mut push = |v: i64, n: u32| bits.extend((0..n).map(|b| v >> b & 1 == 1));
    let mut last = 0;
    let steps: Vec<i64> = values.iter().map(|v| v - std::mem::replace(&mut last, *v)).collect();
    for group in steps.chunks(8) {
        let width = (1..=16).find(|w| group.iter().all(|v| (-(1i64 << (w - 1))..1 << (w - 1)).contains(v))).unwrap();
        push(i64::from(width) - 1, 4);
        group.iter().for_each(|v| push(*v, width));
    }
    bits.resize(bits.len().next_multiple_of(16), false);
    let bytes: Vec<u8> = bits.chunks(8).map(|b| b.iter().enumerate().map(|(i, on)| u8::from(*on) << i).sum()).collect();
    let words = (bytes.len() / 2) as u32;
    chunk(&[1u32.to_le_bytes(), (values.len() as u32).to_le_bytes(), words.to_le_bytes()].concat().into_iter().chain(bytes).collect::<Vec<u8>>())
}

/// Écrit une réponse, son retard à part comme le fait EASE.
fn response(delay_s: f64, value: impl Fn(f64) -> Complex64) -> Vec<u8> {
    let all: Vec<Complex64> = (0..LINES).map(|i| value(hz(i)) * Complex64::from_polar(1.0, TAU * hz(i) * delay_s)).collect();
    let levels: Vec<i64> = all.iter().map(|v| (2000.0 * v.norm().log10()).round() as i64).collect();
    let phases: Vec<i64> = all.iter().map(|v| (1000.0 * v.arg()).round() as i64).collect();
    let both = chunk(&[packed(&levels), packed(&phases)].concat());
    chunk(&[&24u32.to_le_bytes()[..], &hz(0).to_le_bytes(), &(LINES as u32).to_le_bytes(), &both, &delay_s.to_le_bytes()].concat())
}

/// Une direction du fichier : x à gauche, y vers l'arrière, z en haut.
fn toward(polar: f64, meridian: f64) -> DVec3 {
    let (p, m) = (polar.to_radians(), meridian.to_radians());
    DVec3::new(p.sin() * m.cos(), -p.cos(), p.sin() * m.sin())
}

/// `field` : ce que la source rayonne dans une direction (repère du fichier), phase à la source.
fn definition(key: &str, code: u32, meridians: &[f64], field: impl Fn(DVec3, f64) -> Complex64) -> Vec<u8> {
    spread(key, code, false, meridians, field)
}

/// `flush` : mesurée jusqu'à 90° seulement, et là chaque méridien a son point.
fn spread(key: &str, code: u32, flush: bool, meridians: &[f64], field: impl Fn(DVec3, f64) -> Complex64) -> Vec<u8> {
    let inside = |m: f64| (1..if flush { 19 } else { 36 }).map(move |p| (f64::from(p) * 5.0, m));
    let mut directions = vec![(0.0, 0.0)];
    directions.extend(inside(meridians[0]));
    if !flush {
        directions.push((180.0, 0.0));
    }
    directions.extend(meridians[1..].iter().flat_map(|m| inside(*m)));
    let axis = |f| field(toward(0.0, 0.0), f);
    // Une vraie enceinte n'est jamais tout à fait plate ; un trait plat est une source muette.
    let colour = |f: f64| if axis(f).norm() > 1e-3 { 1.0 + 0.3 * f.log2().sin() } else { 1.0 };
    let all: Vec<u8> = directions.iter().enumerate().flat_map(|(i, (p, m))| {
        // Un retard par direction, comme dans les vrais fichiers : il ne doit rien changer.
        response(if i == 0 { 0.0 } else { 1e-4 * (i % 7) as f64 }, |f| field(toward(*p, *m), f) / axis(f))
    }).collect();
    let header = chunk(&[code.to_le_bytes().to_vec(), u32::from(flush).to_le_bytes().to_vec(), doubles(&[5.0, 5.0])].concat());
    let balloon = chunk(&[1u32.to_le_bytes().to_vec(), header, (directions.len() as u32).to_le_bytes().to_vec(), all].concat());
    let inner = [
        text("nom"), text("fabricant"), text("une note"), doubles(&[40.0, 18000.0]), vec![0; 4], balloon,
        vec![0; 4], doubles(&[94.0]), response(0.0031, |f| axis(f) * Complex64::from_polar(1e4 * colour(f), -TAU * f * 0.0031)), vec![7; 50],
    ].concat();
    chunk(&[text(key), chunk(&inner)].concat())
}

/// Position, puis angles de côté, vers le haut et autour de l'axe.
type Place<'a> = (&'a str, [f64; 6]);

/// Des points et des traits, repère du fichier.
type Lines<'a> = (&'a [[f64; 3]], &'a [[u32; 2]]);

fn box_type(name: &str, sources: &[Place]) -> Vec<u8> {
    // 0,6 m de large, 0,4 m de profondeur derrière la face avant, 1 m de haut sous l'origine.
    drawn(name, sources, (&[[-0.3, 0.0, 0.0], [0.3, 0.4, -1.0]], &[]))
}

/// Chaque source joue sans filtre, par une seule entrée.
fn drawn(name: &str, sources: &[Place], lines: Lines) -> Vec<u8> {
    let played: Vec<_> = (0..sources.len()).map(|i| (i, "")).collect();
    boxed(name, sources, &[("Normal", &played)], drawing(false, lines))
}

fn drawing(half: bool, (points, lines): Lines) -> Vec<u8> {
    let corners: Vec<_> = points.iter().map(|p| chunk(&[vec![0; 4], doubles(p), text("p"), vec![0]].concat())).collect();
    let lines: Vec<_> = lines.iter().map(|[a, b]| chunk(&[vec![0; 4], (a + 1).to_le_bytes().to_vec(), (b + 1).to_le_bytes().to_vec(), text("t")].concat())).collect();
    chunk(&[u32::from(half).to_le_bytes().to_vec(), vec![0; 8], list(&corners), list(&lines), list(&[])].concat())
}

/// Une boîte à côtés droits, 0,6 m de profondeur et 0,4 m de haut, `from_m` devant son origine
/// au bord avant ; `next` : l'origine de la suivante, repère du fichier.
fn straight(name: &str, from_m: f64, next: [f64; 3]) -> Vec<u8> {
    let shape = drawing(false, (&[[-0.3, -from_m, 0.0], [0.3, 0.6 - from_m, -0.4], [0.3, 0.6 - from_m, 0.0]], &[]));
    let mut one = boxed(name, &[("s", [0.0; 6])], &[("Normal", &[(0, "")])], shape);
    let at = one.len() - 96;
    one[at..at + 24].copy_from_slice(&doubles(&next));
    one
}

/// L'origine d'une boîte est le point sur lequel elle tourne : derrière, la grappe s'ouvre devant.
#[test]
fn a_box_knows_which_side_it_turns_on() {
    let boxes = [
        straight("Arrière", 0.6, [0.0, 0.0, -0.43]), straight("Avant", 0.0, [0.0, 0.0, -0.43]),
        straight("Transition", 0.6, [0.0, -0.6, -0.43]), straight("Muette", 0.6, [0.0; 3]),
    ];
    let gll = Gll::read(file(&boxes, &sound())).unwrap();
    let gaps: Vec<_> = gll.boxes.iter().map(|b| b.rear_gap_m().map(|g| (g * 1000.0).round())).collect();
    assert_eq!(gaps, [Some(30.0), None, None, None]);
}

/// `presets` : leur nom, puis le rang de chaque source jouée et son filtre.
fn boxed(name: &str, sources: &[Place], presets: &[(&str, &[(usize, &str)])], drawing: Vec<u8>) -> Vec<u8> {
    let sources: Vec<_> = sources.iter().enumerate()
        .map(|(i, (key, at))| chunk(&[text(key), doubles(at), text("source"), text(&format!("s{i}"))].concat())).collect();
    let presets: Vec<_> = presets.iter().map(|(name, played)| {
        let fed = played.iter().flat_map(|(i, filter)| [text(&format!("s{i}")), text(filter)].concat());
        let input = chunk(&[text("entrée"), (played.len() as u32).to_le_bytes().to_vec(), fed.collect(), doubles(&[8.0])].concat());
        chunk(&[text(name), text(name), list(&[input])].concat())
    }).collect();
    chunk(&[text(name), text(name), list(&sources), list(&presets), drawing, vec![0; 72], doubles(&[42.0, 60.0, 90.0])].concat())
}

/// Un étage d'un filtre : son genre, puis ses réglages.
fn section(kind: u32, shape: u32, order: u32, hz: f64, family: u32, q: f64, gain: f64) -> Vec<u8> {
    let codes = [kind, shape, order].iter().flat_map(|v| v.to_le_bytes()).collect();
    let set = chunk(&[codes, doubles(&[hz]), family.to_le_bytes().to_vec(), doubles(&[0.0, q, gain])].concat());
    [1u32.to_le_bytes().to_vec(), chunk(&[chunk(&text("étage")), set].concat())].concat()
}

fn table(last_hz: f64, values: &[Complex64]) -> Vec<u8> {
    let part = |f: fn(&Complex64) -> f64| doubles(&values.iter().map(f).collect::<Vec<_>>());
    let head = [6u32.to_le_bytes(), (values.len() as u32).to_le_bytes()].concat();
    let set = chunk(&[head, part(|v| v.re), vec![0; 4], part(|v| v.im), doubles(&[last_hz])].concat());
    [2u32.to_le_bytes().to_vec(), chunk(&[chunk(&text("tableau")), set].concat())].concat()
}

fn filter(key: &str, inverted: bool, gain_db: f64, delay_s: f64, stages: &[Vec<u8>]) -> Vec<u8> {
    let stages = chunk(&[(stages.len() as u32).to_le_bytes().to_vec(), stages.concat()].concat());
    let set = chunk(&[vec![0; 8], u32::from(inverted).to_le_bytes().to_vec(), doubles(&[gain_db, delay_s]), stages].concat());
    chunk(&[text("filtre"), text(key), list(&[chunk(&[text("neutre"), text("neutre"), set].concat())])].concat())
}

/// Un cadre d'accroche, repère du fichier : où l'enceinte s'accroche, le centre de gravité, la
/// masse et les trous de levage.
fn frame(name: &str, hangs: bool, joint: [f64; 3], cg: [f64; 3], mass: f64, holes: &[[f64; 3]]) -> Vec<u8> {
    let holes: Vec<_> = holes.iter().map(|h| chunk(&[text(""), doubles(h)].concat())).collect();
    // 0,6 m de large et 0,1 m de haut, au-dessus de l'accroche.
    let shape = drawing(false, (&[[-0.3, 0.0, 0.0], [0.3, 0.8, 0.1]], &[]));
    let at = [&joint[..], &cg, &[mass]].concat();
    chunk(&[text(name), u32::from(hangs).to_le_bytes().to_vec(), shape, doubles(&at), list(&holes), text(name)].concat())
}

fn file(boxes: &[Vec<u8>], definitions: &[Vec<u8>]) -> Vec<u8> {
    whole(boxes, &[], &[], definitions, &[])
}

/// La caisse du dessus, celle du dessous, leurs angles en degrés.
type Splays<'a> = (&'a str, &'a str, &'a [f64]);

fn linked(boxes: &[Vec<u8>], links: &[Splays], definitions: &[Vec<u8>]) -> Vec<u8> {
    whole(boxes, &[], links, definitions, &[])
}

fn whole(boxes: &[Vec<u8>], frames: &[Vec<u8>], links: &[Splays], definitions: &[Vec<u8>], filters: &[Vec<u8>]) -> Vec<u8> {
    let links: Vec<_> = links.iter().map(|(upper, lower, splays)| {
        let splays: Vec<_> = splays.iter().map(|s| chunk(&[text("angle"), doubles(&[s.to_radians()])].concat())).collect();
        chunk(&[text(upper), text(lower), text(""), list(&splays)].concat())
    }).collect();
    let main = chunk(&[list(&[]), list(boxes), list(frames), list(&links), list(&[]), list(definitions), list(&[]), list(filters)].concat());
    let words: Vec<u8> = ["Exemple", "", "", "", "", ""].iter().flat_map(|t| text(t)).collect();
    let content = chunk(&[text("nom"), doubles(&[1.0]), text("nom"), vec![0; 4], words, vec![255; 4], main].concat());
    let mut out = [&b"EGLL"[..], &[0; 4], &text("EASE_GLL"), &6u32.to_le_bytes()].concat();
    out.resize(0x3e, 0);
    out.extend(content);
    out
}

fn meridians(start: i32) -> Vec<f64> {
    (0..37).map(|m| f64::from(start + 5 * m)).collect()
}

/// Un point décalé de la source, plus fort de son côté.
fn aimed(offset: DVec3, side: DVec3) -> impl Fn(DVec3, f64) -> Complex64 {
    move |d, f| Complex64::from_polar(1.0 + 0.3 * d.dot(side), TAU * f / SPEED * d.dot(offset))
}

fn pressure(d: &Directivity, point: DVec3, f: f64) -> Complex64 {
    let balloons = Balloons { imported: None, made: Arc::new(d.clone()) };
    let placed = PlacedSource {
        origin: DVec3::ZERO, center: DVec3::ZERO, forward: DVec3::X, up: DVec3::Z, balloons: &balloons,
        pattern: Pattern::Omni, gain: 1.0, delay_s: 0.0, band_hz: None,
    };
    let p = Radiator::new(placed, f, SPEED, 0.0).pressure(point);
    Complex64::new(p.re, p.im)
}

/// Une source haute, tournée à gauche et vers le haut, une autre en bas, asymétriques.
#[test]
fn a_box_with_two_sources_radiates_what_it_describes() {
    let high = aimed(DVec3::new(0.05, 0.02, 0.0), DVec3::X);
    let low = aimed(DVec3::new(0.0, 0.03, 0.04), DVec3::Z);
    let defs = [definition("haut", 2, &meridians(0), &high), definition("bas", 3, &meridians(90), &low)];
    let (yaw, pitch) = (20f64.to_radians(), 15f64.to_radians());
    let gll = Gll::read(file(&[box_type("Caisse", &[("haut", [0.1, 0.0, -0.2, yaw, pitch, 0.0]), ("bas", [0.0, 0.1, -0.7, 0.0, 0.0, 0.0])])], &defs)).unwrap();
    let one = &gll.boxes[0];
    assert_eq!((one.name.as_str(), one.mass_kg, one.size_m()), ("Caisse", Some(42.0), Some([0.6, 1.0, 0.4])));
    let made = gll.convert(one, "essai.gll", None).unwrap();
    let read = Directivity::read(&made.grain).unwrap();
    assert!(read.notes()[0].contains("2 sources lues dans essai.gll"), "{:?}", read.notes());

    // La même chose, comptée à la main dans le repère de l'enceinte : x avant, y gauche.
    let gll_frame = |v: DVec3| DVec3::new(v.y, -v.x, v.z);
    let (centers, turn) = (
        [DVec3::new(0.2, 0.1, 0.3), DVec3::new(0.1, 0.0, -0.2)],
        glam::DQuat::from_rotation_z(yaw) * glam::DQuat::from_rotation_y(-pitch),
    );
    let truth = |point: DVec3, f: f64| -> Complex64 {
        let one = |field: &dyn Fn(DVec3, f64) -> Complex64, center: DVec3, turn: glam::DQuat| {
            let path = point - center;
            field(gll_frame(turn.inverse() * path.normalize()), f) * Complex64::from_polar(1.0 / path.length(), -TAU * f / SPEED * path.length())
        };
        one(&high, centers[0], turn) + one(&low, centers[1], glam::DQuat::IDENTITY)
    };
    for f in [63.0, 250.0, 1000.0, 3000.0] {
        let ahead = DVec3::X * 1000.0;
        let level = truth(ahead, f).norm() * 1000.0;
        for (azimuth, elevation) in [(0.0, 0.0), (40.0, 0.0), (-40.0, 0.0), (0.0, 35.0), (0.0, -35.0), (110.0, 20.0), (-150.0, -50.0)] {
            let (a, e) = (f64::to_radians(azimuth), f64::to_radians(elevation));
            let point = DVec3::new(e.cos() * a.cos(), e.cos() * a.sin(), e.sin()) * 8.0;
            let (got, want) = (pressure(&read, point, f), truth(point, f) / level);
            assert!((got - want).norm() < 0.02 / 8.0, "{f} Hz, {azimuth}° et {elevation}° : {got} au lieu de {want}");
        }
    }
}

/// Un sub livré sans filtre monte un peu, une petite enceinte beaucoup plus.
#[test]
fn a_sub_without_its_filter_is_still_a_sub() {
    for (top_hz, sub) in [(120.0, true), (420.0, true), (6000.0, false)] {
        let field = |_: DVec3, f: f64| Complex64::from(1.0 / (1.0 + (f / top_hz).powi(8)));
        let gll = Gll::read(file(&[box_type("Caisse", &[("a", [0.0; 6])])], &[definition("a", 2, &meridians(0), field)])).unwrap();
        assert_eq!(gll.is_sub(&gll.boxes[0]).unwrap(), sub, "{top_hz} Hz");
    }
}

/// Tout ce qu'un fichier abrège : par quart, tout autour de l'axe, devant seulement ; et une
/// source couchée d'un quart de tour, dont le haut part à droite.
#[test]
fn every_shortened_balloon_is_unfolded() {
    let quarter: Vec<f64> = (0..19).map(|m| f64::from(m) * 5.0).collect();
    let wide = |d: DVec3, _: f64| Complex64::from(1.0 - 0.5 * d.x * d.x - 0.2 * d.z * d.z + 0.3 * d.y);
    let round = |d: DVec3, _: f64| Complex64::from(1.0 - 0.4 * d.y);
    let high = |d: DVec3, _: f64| Complex64::from(1.0 + 0.5 * d.z);
    let defs = [
        spread("quart", 1, false, &quarter, wide), spread("rond", 0, false, &[0.0], round),
        spread("devant", 3, true, &meridians(90), high), spread("quart devant", 1, true, &quarter, wide), definition("haut", 3, &meridians(90), high),
    ];
    let lying = [0.0, 0.0, 0.0, 0.0, 0.0, PI / 2.0];
    let names = ["quart", "rond", "devant", "quart devant", "haut"];
    let boxes: Vec<_> = names.iter().map(|n| box_type(n, &[(n, if *n == "haut" { lying } else { [0.0; 6] })])).collect();
    let gll = Gll::read(file(&boxes, &defs)).unwrap();
    let field = |i: usize| -> &dyn Fn(DVec3, f64) -> Complex64 { [&wide as &dyn Fn(DVec3, f64) -> Complex64, &round, &high, &wide, &high][i] };
    for (i, one) in gll.boxes.iter().enumerate() {
        let read = Directivity::read(&gll.convert(one, "x", None).unwrap().grain).unwrap();
        let flush = one.name.contains("devant");
        assert_eq!(read.notes().iter().any(|n| n.contains("encastrée")), flush);
        for (polar, meridian) in [(0.0, 0.0), (30.0, 0.0), (30.0, 180.0), (50.0, 90.0), (50.0, 270.0), (70.0, 130.0), (75.0, 215.0), (120.0, 40.0), (170.0, 300.0)] {
            let from = toward(polar, meridian);
            // Repère de l'enceinte : x avant, y gauche. Couchée, son haut est à droite et sa gauche en haut.
            let to = if one.name == "haut" { DVec3::new(-from.y, -from.z, from.x) } else { DVec3::new(-from.y, from.x, from.z) };
            let got = pressure(&read, to * 1000.0, 500.0).norm() * 1000.0;
            let want = if flush && polar > 90.0 { 0.0 } else { field(i)(from, 500.0).norm() / field(i)(toward(0.0, 0.0), 500.0).norm() };
            assert!((got - want).abs() < 0.01, "{} à {polar}°, {meridian}° : {got} au lieu de {want}", one.name);
        }
    }
}

/// Face avant au même endroit : le centre d'une fiche plus profonde est plus loin derrière.
#[test]
fn the_front_stays_in_place_on_a_deeper_sheet() {
    let gll = Gll::read(file(&[box_type("Caisse", &[("s", [0.0; 6])])], &[definition("s", 2, &meridians(0), |_, _| Complex64::ONE)])).unwrap();
    let ahead = |depth| {
        let made = gll.convert(&gll.boxes[0], "x", depth).unwrap();
        pressure(&Directivity::read(&made.grain).unwrap(), DVec3::X * 100.0, 200.0).arg()
    };
    let nearer = (ahead(Some(0.8)) - ahead(None)).rem_euclid(TAU);
    assert!((nearer - TAU * 200.0 / SPEED * 0.2).abs() < 1e-3, "{nearer}");
}

#[test]
fn a_silent_or_reversed_box_is_refused_with_a_reason() {
    let defs = [
        definition("s", 2, &meridians(0), |_, _| Complex64::ONE),
        definition("muet", 2, &meridians(0), |_, _| Complex64::new(1e-6, 0.0)),
    ];
    let gll = Gll::read(file(&[box_type("Barre", &[("muet", [0.0; 6])]), box_type("SR", &[("s", [0.0, 0.7, 0.0, PI, 0.0, 0.0])])], &defs)).unwrap();
    assert_eq!(gll.refusal(&gll.boxes[0]), Some("n'a pas de ballon dans ce fichier"));
    assert!(gll.refusal(&gll.boxes[1]).unwrap().contains("cardioïde"));
    assert!(gll.convert(&gll.boxes[1], "x", None).is_err());
}

/// Un fichier abîmé, coupé ou d'une autre version : une phrase, jamais un plantage.
#[test]
fn a_damaged_file_never_panics() {
    let one = boxed("Caisse", &[("s", [0.0; 6])], &[("Normal", &[(0, "f")])], drawing(false, (&POINTS, &outline())));
    let filters = [filter("f", false, 1.0, 0.001, &[section(4, 0, 2, 500.0, 0, 1.0, 3.0), table(20_000.0, &[Complex64::ONE; 9])])];
    let frames = [frame("Cadre", true, [0.0; 3], [0.0; 3], 20.0, &[[0.0, 0.1, 0.1], [0.0, 0.3, 0.1]])];
    let whole = whole(&[one], &frames, &[("Cadre", "Caisse", &[0.0]), ("Caisse", "Caisse", &[1.0])], &sound()[..1], &filters);
    let refused = |bytes: Vec<u8>| Gll::read(bytes).err().expect("un refus");
    assert!(refused(b"PK\x03\x04".to_vec()).contains("pas un fichier GLL"));
    let mut newer = whole.clone();
    newer[18] = 7;
    assert!(refused(newer).contains("version 7"));
    refused(whole[..whole.len() / 2].to_vec());
    let strange = file(&[box_type("Caisse", &[("s", [0.0; 6])])], &[definition("s", 5, &meridians(0), |_, _| Complex64::ONE)]);
    assert!(refused(strange).contains("symétrie de code 5"));

    let mut seed = 1u64;
    for _ in 0..400 {
        let mut bytes = whole.clone();
        for _ in 0..3 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            // Surtout au début : c'est là que sont les tailles.
            let at = (seed >> 33) as usize % if seed & 1 == 0 { 2000 } else { bytes.len() };
            bytes[at] = (seed >> 20) as u8;
        }
        if let Ok(gll) = Gll::read(bytes) {
            gll.boxes.iter().take(1).for_each(|b| drop((gll.convert(b, "x", None), b.model(None), gll.splays(b), b.taper_deg(), gll.frames.first().map(|f| (f.mount(b), gll.carries(f, b))))));
        }
    }
}

/// Une caisse en trapèze avec un creux devant, et une plaque de connecteur dessinée derrière.
const POINTS: [[f64; 3]; 16] = [
    // Dessus : arrière gauche et droit, puis l'avant de droite à gauche, creux compris.
    [0.2, 0.4, -0.05], [-0.2, 0.4, -0.05], [-0.3, 0.0, 0.0], [-0.1, 0.0, 0.0], [0.0, 0.1, -0.0125], [0.3, 0.0, 0.0],
    [0.2, 0.4, -0.25], [-0.2, 0.4, -0.25], [-0.3, 0.0, -0.3], [-0.1, 0.0, -0.3], [0.0, 0.1, -0.2875], [0.3, 0.0, -0.3],
    [0.0, 0.4, -0.1], [0.02, 0.4, -0.1], [0.02, 0.4, -0.12], [0.0, 0.4, -0.12],
];

fn outline() -> Vec<[u32; 2]> {
    let ring = |from: u32, n: u32| (0..n).map(move |i| [from + i, from + (i + 1) % n]);
    ring(0, 6).chain(ring(6, 6)).chain((0..6).map(|i| [i, i + 6])).chain(ring(12, 4)).collect()
}

fn sound() -> Vec<Vec<u8>> {
    vec![definition("s", 2, &meridians(0), |_, _| Complex64::ONE), definition("muet", 2, &meridians(0), |_, _| Complex64::new(1e-6, 0.0))]
}

/// Les triangles d'un STL, en mm.
fn stl(bytes: &[u8]) -> Vec<[DVec3; 3]> {
    let real = |at: usize| f64::from(f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()));
    let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    assert_eq!(bytes.len(), 84 + 50 * count);
    (0..count).map(|i| [0, 1, 2].map(|k| {
        let at = 84 + 50 * i + 12 + 12 * k;
        DVec3::new(real(at), real(at + 4), real(at + 8))
    })).collect()
}

/// Les faces reviennent des traits : la caisse se ferme, le creux est vide, et l'avant est à la
/// même place que celui du ballon.
#[test]
fn a_wireframe_becomes_a_closed_model() {
    let model = |points: &[[f64; 3]], lines: &[[u32; 2]], depth| {
        let gll = Gll::read(file(&[drawn("Caisse", &[("s", [0.0; 6])], (points, lines))], &sound())).unwrap();
        gll.boxes[0].model(depth).map(|m| stl(&m))
    };
    let lines = outline();
    let whole = model(&POINTS, &lines, None).unwrap();
    // Chaque bord de triangle sert à deux triangles : rien n'est ouvert, rien n'est en double.
    let mut sides = std::collections::HashMap::new();
    for t in &whole {
        for k in 0..3 {
            let mut side = [t[k], t[(k + 1) % 3]].map(|p| p.to_array().map(|v| v.round() as i64));
            side.sort_unstable();
            *sides.entry(side).or_insert(0) += 1;
        }
    }
    assert!(sides.values().all(|n| *n == 2), "{sides:?}");
    // Volume du creux ôté : la face du dessus, plate de l'avant à l'arrière, ne le recouvre pas.
    let inside = DVec3::new(200.0 - 30.0, 0.0, 150.0 - 1.0);
    let above = |p: DVec3| whole.iter().filter(|[a, b, c]| {
        let turn = |u: DVec3, v: DVec3| (v - u).truncate().perp_dot((p - u).truncate());
        let s = [turn(*a, *b), turn(*b, *c), turn(*c, *a)];
        (*b - *a).cross(*c - *a).z.abs() > 1.0 && (s.iter().all(|v| *v > 0.0) || s.iter().all(|v| *v < 0.0))
    }).count();
    assert_eq!(above(inside), 0);
    assert_eq!(above(DVec3::new(0.0, 0.0, 0.0)), 2);
    let front = |t: &[[DVec3; 3]]| t.iter().flatten().map(|p| p.x).fold(f64::MIN, f64::max);
    assert!((front(&whole) - 200.0).abs() < 1e-3);
    // Sur une fiche plus profonde, l'avant touche encore la face avant.
    assert!((front(&model(&POINTS, &lines, Some(0.6)).unwrap()) - 300.0).abs() < 1e-3);
    // Une demi-caisse dessinée ouverte se ferme ; un bout de dessin ne passe pas pour une caisse.
    let open: Vec<_> = lines.iter().copied().filter(|[a, b]| !((6..12).contains(a) && (6..12).contains(b))).collect();
    assert_eq!(model(&POINTS, &open, None).unwrap().len(), whole.len());
    assert!(model(&POINTS, &lines[..6], None).is_none() && model(&POINTS, &[], None).is_none());
}

/// Le fichier dit lui-même ce qui s'accroche, et sous quels angles.
#[test]
fn a_box_knows_how_it_hangs() {
    let play: [Place; 1] = [("s", [0.0; 6])];
    let lines = outline();
    let boxes = ["Ligne", "Bas", "Retour"].map(|n| drawn(n, &play, (&POINTS, &lines)));
    let boxes = [&boxes[..], &[box_type("Barre", &[("muet", [0.0; 6])])]].concat();
    let links: [(&str, &str, &[f64]); 5] =
        [("Cadre", "Ligne", &[0.0]), ("Ligne", "Ligne", &[2.0, 0.25, 5.0]), ("Ligne", "Bas", &[3.0]), ("Barre", "Bas", &[7.0]), ("Cadre", "Retour", &[0.0])];
    let gll = Gll::read(linked(&boxes, &links, &sound())).unwrap();
    let splays = |i: usize| gll.splays(&gll.boxes[i]);
    assert_eq!([splays(0), splays(1), splays(2)], [vec![0.25, 2.0, 5.0], vec![3.0], vec![]]);
    // 0,3 m devant, 0,2 m derrière, sur 0,4 m.
    assert!((gll.boxes[0].taper_deg() - 2.0 * f64::atan2(0.05, 0.4).to_degrees()).abs() < 0.01);
}

/// Deux voies au même endroit : le préréglage les raccorde. Une troisième source, qu'il ne joue
/// pas, ne s'entend pas.
#[test]
fn the_first_preset_plays_its_sources_through_its_filters() {
    let flat = |_: DVec3, _: f64| Complex64::ONE;
    // Le grave monte vers la gauche, l'aigu vers le haut : on reconnaît chacun de côté.
    let low = |d: DVec3, _: f64| Complex64::from(1.0 + 0.5 * d.x);
    let high = |d: DVec3, _: f64| Complex64::from(1.0 + 0.5 * d.z);
    let defs = [definition("bas", 4, &(0..72).map(|m| f64::from(m) * 5.0).collect::<Vec<_>>(), low), definition("haut", 3, &meridians(90), high), definition("autre", 2, &meridians(0), flat)];
    let all: [Place; 3] = [("bas", [0.0; 6]), ("haut", [0.0; 6]), ("autre", [0.0; 6])];
    let crossed = |inverted: bool, delay_s: f64, order: u32| [
        filter("lp", false, 0.0, 0.002, &[section(0, 1, order, 1000.0, 2, 0.0, 0.0)]),
        filter("hp", inverted, 0.0, 0.002 + delay_s, &[section(1, 1, order, 1000.0, 2, 0.0, 0.0)]),
    ];
    let shape = || drawing(false, (&[[-0.3, 0.0, 0.0], [0.3, 0.4, -1.0]], &[]));
    let read = |filters: &[Vec<u8>]| {
        let one = boxed("Caisse", &all, &[("Large", &[(0, "lp"), (1, "hp")]), ("Autre", &[(2, "")])], shape());
        let gll = Gll::read(whole(&[one], &[], &[], &defs, filters)).unwrap();
        assert_eq!(gll.boxes[0].sources.len(), 2);
        Directivity::read(&gll.convert(&gll.boxes[0], "x", None).unwrap().grain).unwrap()
    };
    let level = |d: &Directivity, to: DVec3, f: f64| pressure(d, to * 1000.0, f).norm() * 1000.0;
    let good = read(&crossed(false, 0.0, 4));
    assert!(good.notes().iter().any(|n| n.contains("« Large »")) && !good.notes().iter().any(|n| n.contains("s'annulent")));
    for f in [100.0, 700.0, 1000.0, 1500.0, 8000.0] {
        assert!((level(&good, DVec3::X, f) - 1.0).abs() < 0.01, "{f} Hz dans l'axe");
        // Linkwitz-Riley d'ordre 4 : les deux voies restent en phase, et se partagent le son ainsi.
        let r = (f / 1000.0).powi(4);
        let (bass, treble) = (1.0 / (1.0 + r), r / (1.0 + r));
        assert!((level(&good, DVec3::Y, f) - (1.0 + 0.5 * bass)).abs() < 0.02, "{f} Hz à gauche");
        assert!((level(&good, DVec3::Z, f) - (1.0 + 0.5 * treble)).abs() < 0.02, "{f} Hz en haut");
    }
    // Polarité à l'envers, ou une demi-période de retard : elles s'annulent au raccord, et la note le dit.
    for bad in [crossed(true, 0.0, 4), crossed(false, 0.0005, 4), crossed(false, 0.0, 2)] {
        assert!(read(&bad).notes().iter().any(|n| n.contains("s'annulent")));
    }
    assert!(!read(&crossed(true, 0.0, 2)).notes().iter().any(|n| n.contains("s'annulent")));
}

/// Un gain, un filtre en cloche et un tableau se retrouvent dans le partage entre deux sources.
#[test]
fn every_filter_stage_weighs_as_written() {
    let left = |d: DVec3, _: f64| Complex64::from(1.0 + 0.5 * d.x);
    let flat = |_: DVec3, _: f64| Complex64::ONE;
    let around: Vec<f64> = (0..72).map(|m| f64::from(m) * 5.0).collect();
    let defs = [definition("a", 4, &around, left), definition("b", 2, &meridians(0), flat)];
    // De 0 à 32 kHz par pas de 500 Hz ; la première valeur n'a jamais été mesurée.
    let steps: Vec<Complex64> = (0..65).map(|i| if i == 0 { Complex64::from(1e9) } else { Complex64::from(if i < 4 { 1.0 } else { 3.0 }) }).collect();
    for (stage, gain, at) in [
        (vec![], 6.0206, [(200.0, 2.0), (4000.0, 2.0)]),
        (vec![section(4, 0, 2, 1000.0, 0, 2.0, 6.0206)], 0.0, [(1000.0, 2.0), (60.0, 1.0)]),
        (vec![section(5, 0, 1, 1000.0, 0, 0.0, 6.0206)], 0.0, [(30.0, 2.0), (16_000.0, 1.0)]),
        (vec![section(6, 0, 1, 1000.0, 0, 0.0, 6.0206)], 0.0, [(30.0, 1.0), (16_000.0, 2.0)]),
        (vec![table(32_000.0, &steps)], 0.0, [(100.0, 1.0), (5000.0, 3.0)]),
    ] {
        let one = boxed("Caisse", &[("a", [0.0; 6]), ("b", [0.0; 6])], &[("p", &[(0, "f"), (1, "")])], drawing(false, (&[[-0.3, 0.0, 0.0], [0.3, 0.4, -1.0]], &[])));
        let gll = Gll::read(whole(&[one], &[], &[], &defs, &[filter("f", false, gain, 0.0, &stage)])).unwrap();
        let read = Directivity::read(&gll.convert(&gll.boxes[0], "x", None).unwrap().grain).unwrap();
        for (f, weight) in at {
            let got = pressure(&read, DVec3::Y * 1000.0, f).norm() / pressure(&read, DVec3::X * 1000.0, f).norm();
            let want = (1.5 * weight + 1.0) / (weight + 1.0);
            assert!((got - want).abs() < 0.01, "{f} Hz : {got} au lieu de {want}");
        }
    }
    // Inconnu, entre deux sources : refusé plutôt que mal sommé. Seule, elle est ramenée à plat.
    let strange = [filter("f", false, 0.0, 0.0, &[section(3, 9, 9, 1000.0, 9, 0.0, 0.0)])];
    let shape = || drawing(false, (&[[-0.3, 0.0, 0.0], [0.3, 0.4, -1.0]], &[]));
    let both = boxed("Deux", &[("a", [0.0; 6]), ("b", [0.0; 6])], &[("p", &[(0, "f"), (1, "")])], shape());
    let gll = Gll::read(whole(&[both, boxed("Une", &[("a", [0.0; 6])], &[("p", &[(0, "f")])], shape())], &[], &[], &defs, &strange)).unwrap();
    assert!(gll.convert(&gll.boxes[0], "x", None).err().unwrap().contains("pas encore pris en charge"));
    assert!(gll.convert(&gll.boxes[1], "x", None).is_ok());
}

/// Deux plans mesurés : entre les deux, le ballon garde la forme d'une ellipse.
#[test]
fn two_measured_planes_make_a_round_balloon() {
    let narrow = |d: DVec3, _: f64| {
        let turn = d.x.hypot(d.z).atan2(-d.y).to_degrees();
        let half = if d.x.abs() > d.z.abs() { 45.0 } else { 20.0 };
        Complex64::from(10f64.powf(-6.0 * (turn / half).powi(2).min(4.0) / 20.0))
    };
    let mut def = Vec::new();
    // Le pas du méridien s'écrit dans l'en-tête : 90° au lieu de 5.
    let bytes = definition("s", 1, &[0.0, 90.0], narrow);
    let five = doubles(&[5.0, 5.0]);
    let at = bytes.windows(16).position(|w| w == five).unwrap();
    def.extend_from_slice(&bytes[..at]);
    def.extend(doubles(&[90.0]));
    def.extend_from_slice(&bytes[at + 8..]);
    let gll = Gll::read(file(&[box_type("Caisse", &[("s", [0.0; 6])])], &[def])).unwrap();
    let read = Directivity::read(&gll.convert(&gll.boxes[0], "x", None).unwrap().grain).unwrap();
    assert!(read.notes().iter().any(|n| n.contains("interpolé")));
    let lost = |polar: f64, meridian: f64| {
        let d = toward(polar, meridian);
        -20.0 * (pressure(&read, DVec3::new(-d.y, d.x, d.z) * 1000.0, 1000.0).norm() * 1000.0).log10()
    };
    for meridian in [0.0f64, 30.0, 45.0, 60.0, 90.0, 135.0, 250.0] {
        let (c, s) = (meridian.to_radians().cos().powi(2), meridian.to_radians().sin().powi(2));
        let want = 6.0 * (20f64 / 45.0).powi(2) * c + 6.0 * s;
        assert!((lost(20.0, meridian) - want).abs() < 0.15, "à {meridian}° : {} au lieu de {want}", lost(20.0, meridian));
    }
}

/// Un dessin par moitié se complète par son image, et un dessin dix fois trop petit s'agrandit.
#[test]
fn a_half_drawing_and_a_tiny_one_find_their_size() {
    // La moitié gauche d'une boîte ; les traits vers l'autre côté portent un numéro négatif.
    let half = [[0.3, 0.0, 0.0], [0.3, 0.4, 0.0], [0.3, 0.4, -0.5], [0.3, 0.0, -0.5]];
    let other = |i: u32| (-(i as i32 + 1)) as u32 - 1;
    let mut lines: Vec<[u32; 2]> = (0..4).map(|i| [i, (i + 1) % 4]).collect();
    lines.extend((0..4).map(|i| [i, other(i)]));
    let boxes = [
        boxed("Moitié", &[("s", [0.0; 6])], &[("p", &[(0, "")])], drawing(true, (&half, &lines))),
        boxed("Petite", &[("s", [0.0; 6])], &[("p", &[(0, "")])], drawing(false, (&[[-0.03, 0.0, 0.0], [0.03, 0.04, -0.05]], &[]))),
    ];
    let gll = Gll::read(file(&boxes, &sound())).unwrap();
    for one in &gll.boxes {
        let size = one.size_m().unwrap();
        assert!(size.iter().zip([0.6, 0.5, 0.4]).all(|(a, b)| (a - b).abs() < 1e-9), "{} : {size:?}", one.name);
        let made = gll.convert(one, "x", None).unwrap();
        assert_eq!(Directivity::read(&made.grain).unwrap().notes().iter().any(|n| n.contains("dix fois")), one.name == "Petite");
    }
    assert_eq!(stl(&gll.boxes[0].model(None).unwrap()).len(), 12);
}

/// Un cadre se place par rapport au dessus de l'enceinte : ses trous, son poids, son sommet.
#[test]
fn a_frame_knows_where_it_sits_on_its_box() {
    // L'enceinte : 0,4 m de profondeur derrière son origine, le dessus à son niveau.
    let boxes = [box_type("Ligne", &[("s", [0.0; 6])]), box_type("Seule", &[("s", [0.0; 6])])];
    let (joint, cg) = ([0.0, 0.05, -0.1], [0.0, 0.3, 0.0]);
    let holes = [[0.0, 0.1, 0.05], [0.0, 0.65, 0.05], [0.0, 0.05, -0.1]];
    let frames = [
        frame("Sol", false, joint, cg, 20.0, &holes), frame("No frame", true, joint, cg, 20.0, &holes),
        frame("Cadre", true, joint, cg, 20.0, &holes), frame("Muet", true, joint, [0.0; 3], 0.0, &holes[..1]),
    ];
    let gll = Gll::read(whole(&boxes, &frames, &[("Cadre", "Ligne", &[0.0]), ("Ligne", "Ligne", &[2.0])], &sound(), &[])).unwrap();
    assert_eq!(gll.frames.iter().map(|f| (f.name.as_str(), f.mass_kg)).collect::<Vec<_>>(), [("Cadre", Some(20.0)), ("Muet", None)]);
    assert!(gll.carries(&gll.frames[0], &gll.boxes[0]) && !gll.carries(&gll.frames[0], &gll.boxes[1]));
    let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6;
    let mount = gll.frames[0].mount(&gll.boxes[0]).unwrap();
    // Le dernier trou est celui de l'enceinte : on ne lève pas par lui.
    assert_eq!(mount.pickups.len(), 2);
    assert!(near(mount.pickups[0], [-150.0, 150.0]) && near(mount.pickups[1], [400.0, 150.0]), "{:?}", mount.pickups);
    assert!(near(mount.cg.unwrap(), [50.0, 100.0]) && (mount.size.unwrap().top - 200.0).abs() < 1e-6);
    let empty = gll.frames[1].mount(&gll.boxes[0]).unwrap();
    assert!(empty.pickups.is_empty() && empty.cg.is_none());
}

/// Deux versions qui vont dans les deux sens sont interchangeables ; un lien à sens unique relie
/// deux groupes, et ce qui n'est relié à rien reste seul.
#[test]
fn the_file_tells_which_boxes_mix() {
    let play: [Place; 1] = [("s", [0.0; 6])];
    let boxes = ["Ligne 70", "Ligne 110", "Petite", "Autre"].map(|n| box_type(n, &play));
    let links: [Splays; 8] = [
        ("Ligne 70", "Ligne 70", &[1.0]), ("Ligne 110", "Ligne 110", &[1.0]), ("Ligne 70", "Ligne 110", &[2.0, -3.0, 1.0]), ("Ligne 110", "Ligne 70", &[1.0]),
        ("Ligne 110", "Petite", &[0.0]), ("Petite", "Petite", &[1.0]), ("Autre", "Autre", &[1.0]), ("Autre", "Petite", &[-2.0]),
    ];
    let gll = Gll::read(linked(&boxes, &links, &sound())).unwrap();
    let all = [0, 1, 2, 3];
    assert_eq!(gll.joint(&gll.boxes[0], &gll.boxes[1]), Some(vec![1.0, 2.0]));
    assert_eq!(gll.joint(&gll.boxes[2], &gll.boxes[1]), None);
    assert_eq!(gll.systems(&all), [vec![0, 1], vec![2], vec![3]]);
    assert_eq!((gll.connected(&all, 2), gll.connected(&all, 3)), (vec![0, 1, 2], vec![3]));
}
