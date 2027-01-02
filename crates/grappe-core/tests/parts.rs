//! Une pièce envoyée arrive entière, et n'écrase rien sans qu'on le demande.

use grappe_core::blank::{self, NewBar, NewBumper, NewSpeaker, SpeakerKind};
use grappe_rigging::bumper::{bar_mounts, BumperBarModel, BumperModel};
use grappe_rigging::cluster::Cluster;
use grappe_core::equipment::{fingerprint, EmbeddedMesh, Equipment, Folder};
use grappe_loudspeaker::SpeakerData;
use grappe_core::parts::{compare, gather, read, settle, write, Action, Choice, Family, Key, Status};
use grappe_rigging::settings::Settings;
use grappe_core::speaker::SpeakerModel;
use grappe_rigging::speaker::{check_joint, check_rear_bar, geometry_report, SpeakerGeometry};
use grappe_rigging::vector::Vec2;
use std::collections::BTreeMap;
use std::io::Cursor;

macro_rules! asset {
    ($path:literal) => {
        serde_json::from_str(include_str!(concat!("../../../", $path))).unwrap()
    };
}
const MESH: &[u8] = b"un modele 3D";
const SETS: [(&str, &[u8]); 2] = [
    ("guide-isophase-vertical", include_bytes!("../../../pieces/sa303/speaker-data/sa303-isophase/measurements/guide-isophase-vertical.set")),
    ("guide-isophase-horizontal", include_bytes!("../../../pieces/sa303/speaker-data/sa303-isophase/measurements/guide-isophase-horizontal.set")),
];

fn key(kind: Family, id: &str) -> Key {
    Key { kind, id: id.into() }
}

fn library() -> Equipment {
    let mut speaker: SpeakerModel = asset!("pieces/sa303/speakers/sa303-isophase.json");
    (speaker.id, speaker.name) = ("a-moi".into(), "À moi".into());
    speaker.compatible_below[0].speaker_model_id = "a-moi".into();
    let mut bumper: BumperModel = asset!("pieces/sa303/bumpers/sa303-bumper.json");
    bumper.id = "mon-bumper".into();
    bumper.compatible_speakers[0].speaker_model_id = "a-moi".into();
    bumper.bumper_bar_id = Some("ma-barre".into());
    let mut bar: BumperBarModel = asset!("pieces/sa303/bumper-bars/sa303-bumper-bar.json");
    (bar.id, bar.compatible_bumpers) = ("ma-barre".into(), vec![]);
    Equipment {
        speakers: vec![speaker, asset!("pieces/sa303/speakers/sa303-cca.json")],
        bumpers: vec![bumper, asset!("pieces/sa303/bumpers/sa303-bumper.json")],
        bumper_bars: vec![asset!("pieces/sa303/bumper-bars/sa303-bumper-bar.json"), bar],
        ..Default::default()
    }
}

fn folder(id: &str) -> Result<Option<Folder>, String> {
    if id != "a-moi" {
        return Ok(None);
    }
    let mut data: SpeakerData = asset!("pieces/sa303/speaker-data/sa303-isophase/speaker.json");
    data.speaker_id = id.into();
    let sets = SETS.iter().map(|(id, bytes)| (id.to_string(), fingerprint(bytes))).collect::<BTreeMap<_, _>>();
    Ok(Some(Folder { data, sets, mesh: Some(EmbeddedMesh { source: fingerprint(MESH), light: None }), balloons: None }))
}

fn open(hash: &str) -> Result<Vec<u8>, String> {
    let all = SETS.iter().map(|s| s.1).chain([MESH]);
    all.into_iter().find(|b| fingerprint(b) == hash).map(<[u8]>::to_vec).ok_or_else(|| "introuvable".into())
}

fn sent() -> (Equipment, Vec<u8>) {
    let wanted = [key(Family::Speakers, "a-moi"), key(Family::Bumpers, "mon-bumper")];
    let parts = gather(&library(), &wanted, folder).unwrap();
    let mut out = Cursor::new(Vec::new());
    write(&mut out, &parts, open).unwrap();
    (parts, out.into_inner())
}

#[test]
fn a_sent_part_arrives_whole() {
    let (parts, file) = sent();
    assert_eq!(parts.bumper_bars[0].id, "ma-barre", "le bumper emporte sa barre");
    let mut files = 0;
    let got = read(Cursor::new(&file), |_, _| { files += 1; Ok(()) }).unwrap();
    assert_eq!((got, files), (parts.clone(), 3));

    // Un fichier lourd introuvable arrête l'envoi.
    assert!(write(Cursor::new(Vec::new()), &parts, |_| Err("absent".into())).is_err());
    assert!(read(Cursor::new(b"PK n'importe quoi".to_vec()), |_, _| Ok(())).is_err());
}

/// Son et accroche ensemble : la SA303 entière, avec son vrai modèle 3D.
#[test]
fn a_whole_system_fits_in_one_grain() {
    let glb: &[u8] = include_bytes!("../../../pieces/sa303/speaker-data/shared/sa303-2.glb");
    let sets = [
        ("sa303-isophase", "guide-isophase-vertical", SETS[0].1),
        ("sa303-isophase", "guide-isophase-horizontal", SETS[1].1),
        ("sa303-cca", "guide-20deg-vertical", include_bytes!("../../../pieces/sa303/speaker-data/sa303-cca/measurements/guide-20deg-vertical.set")),
        ("sa303-cca", "guide-isophase-horizontal", include_bytes!("../../../pieces/sa303/speaker-data/sa303-cca/measurements/guide-isophase-horizontal.set")),
    ];
    let shipped = Equipment {
        speakers: vec![asset!("pieces/sa303/speakers/sa303-isophase.json"), asset!("pieces/sa303/speakers/sa303-cca.json")],
        bumpers: vec![asset!("pieces/sa303/bumpers/sa303-bumper.json")],
        bumper_bars: vec![asset!("pieces/sa303/bumper-bars/sa303-bumper-bar.json")],
        ..Default::default()
    };
    let folder = |id: &str| {
        let data: SpeakerData = if id == "sa303-cca" { asset!("pieces/sa303/speaker-data/sa303-cca/speaker.json") } else { asset!("pieces/sa303/speaker-data/sa303-isophase/speaker.json") };
        let sets = sets.iter().filter(|s| s.0 == id).map(|s| (s.1.to_string(), fingerprint(s.2))).collect();
        Ok(Some(Folder { data, sets, mesh: Some(EmbeddedMesh { source: fingerprint(glb), light: None }), balloons: None }))
    };
    let wanted = [key(Family::Speakers, "sa303-isophase"), key(Family::Speakers, "sa303-cca"), key(Family::Bumpers, "sa303-bumper")];
    let parts = gather(&shipped, &wanted, folder).unwrap();
    let mut file = Cursor::new(Vec::new());
    write(&mut file, &parts, |hash| {
        let all = sets.iter().map(|s| s.2).chain([glb]);
        all.into_iter().find(|b| fingerprint(b) == hash).map(<[u8]>::to_vec).ok_or_else(|| "introuvable".into())
    }).unwrap();
    let got = read(file, |_, _| Ok(())).unwrap();
    assert_eq!((got.speakers.len(), got.bumpers.len(), got.bumper_bars.len(), got.folders.len()), (2, 1, 1, 2));
    assert_eq!(got, parts);
}

#[test]
fn a_file_that_lies_is_refused() {
    let (parts, _) = sent();
    let refused = |change: fn(&mut Equipment)| {
        let mut parts = parts.clone();
        change(&mut parts);
        let mut out = Cursor::new(Vec::new());
        write(&mut out, &parts, |h| open(h).or(Ok(b"autre chose".to_vec()))).unwrap();
        read(Cursor::new(out.into_inner()), |_, _| Ok(())).unwrap_err()
    };
    assert!(refused(|p| p.speakers[0].id = "../../x".into()).contains("identifiant"));
    assert!(refused(|p| p.speakers[0].mechanical.mass_kg = -4.0).contains("masse"));
    assert!(refused(|p| p.folders[0].data.mesh.as_mut().unwrap().file = "x.html".into()).contains("STL"));
    assert!(refused(|p| p.folders[0].mesh.as_mut().unwrap().source = fingerprint(b"?")).contains("a changé"));
    assert!(refused(|p| p.folders[0].data.speaker_id = "ailleurs".into()).contains("de trop"));
    let fake = |p: &mut Equipment| *p.folders[0].sets.values_mut().next().unwrap() = fingerprint(b"autre chose");
    assert!(refused(fake).contains("relevé illisible"));
}

#[test]
fn what_the_library_has_is_told_apart() {
    let (parts, _) = sent();
    let original = |k: &Key| k.id.starts_with("sa303");
    let status = |parts: &Equipment, library: &Equipment| -> Vec<_> {
        let found = compare(parts, library, original, folder).unwrap();
        found.into_iter().map(|i| (i.key.id, i.status, i.parts, i.replaceable)).collect()
    };
    assert!(status(&parts, &library()).iter().all(|s| s.1 == Status::Same));
    assert!(status(&parts, &Equipment::default()).iter().all(|s| s.1 == Status::New));

    let mut other = parts.clone();
    other.speakers[0].mechanical.mass_kg += 1.0;
    other.folders[0].mesh = None;
    other.folders[0].data.mesh = None;
    assert_eq!(status(&other, &library())[0], ("a-moi".into(), Status::Different, vec!["fiche", "modèle 3D"], true));

    // Une pièce d'origine ne se remplace pas, un caisson ne prend pas la place d'une enceinte.
    let mut cca = gather(&library(), &[key(Family::Speakers, "sa303-cca")], folder).unwrap();
    cca.speakers[0].mechanical.mass_kg += 1.0;
    assert_eq!(status(&cca, &library())[0].3, false);
    let cabinet = serde_json::json!({"id": "a-moi", "name": "Sub", "kind": "subwoofer", "width": 500, "height": 500,
        "depth": 500, "massKg": 30, "bandHz": [30, 100], "coverageHorizontalDeg": 360, "coverageVerticalDeg": 360});
    let sub = Equipment { cabinets: vec![serde_json::from_value(cabinet).unwrap()], ..Default::default() };
    let found = &status(&sub, &library())[0];
    assert_eq!((found.1, found.3), (Status::Different, false));
}

#[test]
fn a_part_kept_next_to_mine_brings_its_references_along() {
    let (parts, _) = sent();
    let all = |speaker: Action, bumper: Action, bar: Action| {
        let one = |key: Key, action: Action| Choice { key, action };
        [one(key(Family::Speakers, "a-moi"), speaker), one(key(Family::Bumpers, "mon-bumper"), bumper), one(key(Family::BumperBars, "ma-barre"), bar)]
    };
    let copy = |id: &str| Action::Copy { new_id: id.into() };
    let got = settle(parts.clone(), &all(copy("s2"), copy("b2"), copy("r2"))).unwrap();
    assert_eq!((got.speakers[0].id.as_str(), got.speakers[0].name.as_str()), ("s2", "À moi (reçue)"));
    assert_eq!(got.speakers[0].compatible_below[0].speaker_model_id, "s2");
    assert_eq!(got.folders[0].data.speaker_id, "s2");
    assert_eq!(got.bumpers[0].compatible_speakers[0].speaker_model_id, "s2");
    assert_eq!(got.bumpers[0].bumper_bar_id.as_deref(), Some("r2"));

    let got = settle(parts.clone(), &all(Action::Skip, Action::Take, Action::Skip)).unwrap();
    assert!(got.speakers.is_empty() && got.folders.is_empty() && got.bumper_bars.is_empty());
    assert_eq!(got.bumpers[0].bumper_bar_id.as_deref(), Some("ma-barre"));
    assert!(settle(parts, &[]).is_err());

    // Une barre reçue ne devient pas celle d'un bumper déjà là.
    let shipped = gather(&library(), &[key(Family::Bumpers, "sa303-bumper")], folder).unwrap();
    let choices = [
        Choice { key: key(Family::Bumpers, "sa303-bumper"), action: copy("b3") },
        Choice { key: key(Family::BumperBars, "sa303-bumper-bar"), action: copy("a-first") },
    ];
    let got = settle(shipped, &choices).unwrap();
    assert!(got.bumper_bars[0].compatible_bumpers.is_empty());
    assert_eq!(got.bumpers[0].bumper_bar_id.as_deref(), Some("a-first"));
}

fn new_speaker(width: f64, height: f64, depth: f64, angle: f64) -> NewSpeaker {
    NewSpeaker { id: "neuve".into(), name: "Neuve".into(), kind: SpeakerKind::LineSource, width, height, depth, total_vertical_angle: angle, mass_kg: 40.0, rear_gap_mm: None }
}

/// De la petite 6 pouces au grand sub : la proposition ferme, et se calcule.
#[test]
fn a_blank_part_closes_and_hangs_whatever_its_size() {
    for (w, h, d, angle) in [(550.0, 250.0, 400.0, 5.0), (700.0, 250.0, 480.0, 10.0), (1200.0, 550.0, 700.0, 20.0), (1300.0, 700.0, 1000.0, 0.0), (1000.0, 400.0, 500.0, 10.0)] {
        let size = format!("{w} x {h} x {d}, {angle} deg");
        let s = blank::speaker(&new_speaker(w, h, d, angle)).expect(&size);
        assert!(s.to_confirm);
        let left = check_rear_bar(&s.mechanical).unwrap_or_else(|e| panic!("{size} : {}", e.reason));
        assert!(left.is_empty(), "{size} : {left:?}");
        check_joint(&s.rigging(), &s.rigging()).expect(&size);
        geometry_report(&s.mechanical).unwrap_or_else(|e| panic!("{size} : {e}"));
        assert!(s.mechanical.splay_grid.len() >= 3, "{size} : {:?}", s.mechanical.splay_grid);
        // Tous les trous sont dans la caisse.
        let geo = SpeakerGeometry::compute(&s.mechanical);
        let inside = |x: f64, y: f64| {
            let half = h / 2.0 - (x + d / 2.0) * (angle / 2.0).to_radians().tan();
            x < d / 2.0 - 15.0 && y.abs() < half - 15.0
        };
        let crown = s.mechanical.splay_grid.iter().map(|&k| geo.crown(k));
        for p in crown.chain([geo.anchor_local, geo.latch_local]) {
            assert!(inside(p.x, p.y), "{size} : trou en {p:?}");
        }

        let b = blank::bumper(&NewBumper { id: "nb".into(), name: "Bumper".into(), mass_kg: 30.0, wll_kg: Some(1000.0) }, &s).expect(&size);
        assert!(b.closure(&s.rigging()).unwrap().norm() < 0.01, "{size}");
        let bar = blank::bumper_bar(&NewBar { id: "nr".into(), name: "Barre".into(), length: 1500.0, mass_kg: 20.0, wll_kg: 1000.0 }, &b).expect(&size);
        assert_eq!(bar_mounts(&b.rigging, &bar.geometry).len(), 2, "{size}");

        let b = BumperModel { bumper_bar_id: Some("nr".into()), ..b };
        for support in ["bumper", "bar"] {
            let cluster: Cluster = serde_json::from_value(serde_json::json!({
                "id": "g", "name": "g", "speakerModelIds": ["neuve", "neuve", "neuve"], "compartment": "flown",
                "joints": [{"splay": 0.0}, {"splay": s.mechanical.splay_grid[1]}], "imposedTilt": null, "pullBackAngle": null,
                "pullBackEnabled": false, "manualPullBackTensionN": null, "bumperModelId": "nb", "bumperHeight": 0.0,
                "rigging": {"support": support, "points": 1, "barMountIndex": null},
            })).unwrap();
            let r = grappe_rigging::compute_cluster(&[s.rigging()], &cluster, &Settings::default(), &b, &[bar.clone()])
                .unwrap_or_else(|e| panic!("{size}, {support} : {}", e.reason));
            assert_eq!(r.total_mass_kg, 120.0);
            let expected: &[&str] = if support == "bar" { &["Neuve", "Bumper", "Barre"] } else { &["Neuve", "Bumper"] };
            assert_eq!(r.to_confirm, expected, "ces charges sont provisoires");
        }
    }
    assert!(blank::speaker(&new_speaker(500.0, 200.0, 900.0, 20.0)).unwrap_err().contains("pointue"));
}

/// De combien deux silhouettes se croisent, mm ; négatif : elles sont séparées.
fn overlap(a: [Vec2; 4], b: [Vec2; 4]) -> f64 {
    let sides = |p: [Vec2; 4]| (0..4).map(move |i| p[(i + 1) % 4] - p[i]);
    let span = |p: [Vec2; 4], n: Vec2| p.iter().map(|v| v.dot(n)).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
    sides(a).chain(sides(b)).map(|s| {
        let n = Vec2::new(-s.y, s.x).normalize();
        let ((l, h), (m, k)) = (span(a, n), span(b, n));
        h.min(k) - l.max(m)
    }).fold(f64::MAX, f64::min)
}

/// Des caisses à côtés droits ne peuvent s'incliner qu'en tournant sur l'arrière. Aux cotes
/// d'une PANTHER et d'une K1, puis d'une caisse en coin tournée sur l'arrière.
#[test]
fn straight_boxes_open_at_the_front_without_crossing() {
    for (height, depth, wedge, gap, splays) in [
        (358.0, 565.0, 0.0, 35.0, vec![0.5, 1.0, 5.0, 9.0]), (434.0, 505.0, 0.0, 0.0, vec![0.0, 2.0, 5.0]), (400.0, 500.0, 6.0, 0.0, vec![6.0, 10.0]),
    ] {
        let size = format!("{height} x {depth}, {wedge} deg");
        let new = NewSpeaker { rear_gap_mm: Some(gap), ..new_speaker(1000.0, height, depth, wedge) };
        let make = |new: &NewSpeaker| blank::array_box(new, "", splays.clone(), [90.0, 10.0], 50.0, None).unwrap();
        let s = make(&new);
        let m = &s.mechanical;
        assert!(check_rear_bar(m).unwrap().is_empty(), "{size}");
        geometry_report(m).unwrap_or_else(|e| panic!("{size} : {e}"));
        check_joint(&s.rigging(), &s.rigging()).expect(&size);
        let b = blank::bumper(&NewBumper { id: "nb".into(), name: "Bumper".into(), mass_kg: 30.0, wll_kg: Some(1000.0) }, &s).expect(&size);
        assert!(b.closure(&s.rigging()).unwrap().norm() < 0.01, "{size}");

        let geo = SpeakerGeometry::compute(m);
        let inside = |p: Vec2| p.x > 15.0 - depth / 2.0 && p.x < depth / 2.0 - 5.0 && p.y.abs() < height / 2.0 - 15.0;
        for p in splays.iter().map(|k| geo.crown(*k)).chain([geo.anchor_local, geo.latch_local]) {
            assert!(inside(p), "{size} : trou en {p:?}");
        }
        assert_eq!(geo.pull_back_point(), geo.hb, "le pull-back reste derrière");
        for compartment in ["flown", "stacked"] {
            let joints: Vec<_> = splays.iter().map(|k| serde_json::json!({ "splay": k })).collect();
            let cluster: Cluster = serde_json::from_value(serde_json::json!({
                "id": "g", "name": "g", "speakerModelIds": vec!["neuve"; splays.len() + 1], "compartment": compartment,
                "joints": joints, "imposedTilt": null, "pullBackAngle": null, "pullBackEnabled": false,
                "manualPullBackTensionN": null, "bumperModelId": "nb", "bumperHeight": 0.0,
                "rigging": {"support": "bumper", "points": 1, "barMountIndex": null},
            })).unwrap();
            let r = grappe_rigging::compute_cluster(&[s.rigging()], &cluster, &Settings::default(), &b, &[])
                .unwrap_or_else(|e| panic!("{size}, {compartment} : {}", e.reason));
            let (hinge, bar) = (r.bumper_view.pivot_point_global.unwrap(), r.bumper_view.orientation_point_global.unwrap());
            assert!(hinge.x > bar.x, "{size}, {compartment} : la charnière est derrière");
            let shapes: Vec<_> = r.speakers.iter().map(|i| i.outline.map(|p| i.o + p.rotate(i.phi))).collect();
            for (i, pair) in shapes.windows(2).enumerate() {
                let crossed = overlap(pair[0], pair[1]);
                assert!(crossed < 0.1, "{size}, {compartment}, {} deg : {crossed:.1} mm", splays[i]);
                // Les arrières restent l'un contre l'autre, l'avant s'ouvre.
                let [front, rear] = [(3, 0), (2, 1)].map(|(low, high)| (pair[0][low] - pair[1][high]).norm());
                assert!((rear - gap.max(2.4)).abs() < 8.0, "{size} : {rear}");
                assert!(front >= rear - 0.1 || wedge > 0.0, "{size} : {front} contre {rear}");
            }
            assert!(r.joints.iter().all(|j| j.moment_residual_nmm < 1.0 && j.f_pivot_n.is_finite()), "{size}");
        }
        // Tournée sur l'avant, la même se croise dès que l'angle dépasse son dièdre.
        let front = make(&NewSpeaker { rear_gap_mm: None, ..new });
        let place = |g: &SpeakerGeometry, k: f64| grappe_rigging::speaker::speaker_outline(m).map(|p| g.pv_at(k) + (p - g.ht).rotate(k.to_radians()));
        let last = splays[splays.len() - 1];
        assert!(overlap(grappe_rigging::speaker::speaker_outline(m), place(&SpeakerGeometry::compute(&front.mechanical), last)) > 10.0, "{size}");
    }
    // Une fiche n'a qu'une charnière : mêlées à une caisse qui tourne sur l'avant, elles font pareil.
    let rear = NewSpeaker { rear_gap_mm: Some(35.0), ..new_speaker(1000.0, 358.0, 565.0, 0.0) };
    let gap = |boxes: &[NewSpeaker]| blank::SharedJoint::of(boxes).unwrap().rear_gap_mm();
    assert_eq!((gap(&[rear.clone(), rear.clone()]), gap(&[rear, new_speaker(1000.0, 358.0, 565.0, 10.0)])), (Some(35.0), None));
}

/// Un dièdre faussé par une ferrure laisse place à celui que demandent ses angles.
#[test]
fn a_wrong_wedge_gives_way_to_the_splays() {
    let wedge = |new: NewSpeaker, widest: f64| blank::plausible(new, widest).total_vertical_angle;
    assert_eq!(wedge(new_speaker(700.0, 283.0, 504.0, 26.7), 14.0), 14.0);
    assert_eq!(wedge(new_speaker(700.0, 283.0, 504.0, 13.2), 14.0), 13.2, "celui du fichier, s'il est possible");
    let most = wedge(new_speaker(700.0, 331.0, 354.0, 39.0), 40.0);
    assert!((32.0..34.0).contains(&most), "{most}");
}

/// L'enceinte d'exemple, en `.grain` à ballons.
fn balloons() -> Vec<u8> {
    let out = std::env::temp_dir().join(format!("grappe-parts-ballons-{}.grain", std::process::id()));
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/grain/exemples/enceinte");
    grain_format::pack(&source, &out).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    std::fs::remove_file(out).unwrap();
    bytes
}

#[test]
fn balloons_travel_with_their_speaker() {
    let grain = balloons();
    let with = |variant: &str| {
        let mut parts = sent().0;
        let folder = &mut parts.folders[0];
        folder.balloons = Some(fingerprint(&grain));
        folder.data.balloons = Some(serde_json::from_value(serde_json::json!({
            "file": "balloons-1.grain", "source": "exemple.grain", "variant": variant, "variants": ["isophase", "cca", "absente"],
            "bandHz": [20.0, 20000.0], "synthetic": true,
        })).unwrap());
        parts
    };
    let send = |parts: &Equipment| {
        let mut out = Cursor::new(Vec::new());
        write(&mut out, parts, |h| if h == fingerprint(&grain) { Ok(grain.clone()) } else { open(h) }).unwrap();
        read(Cursor::new(out.into_inner()), |_, _| Ok(()))
    };
    let parts = with("isophase");
    assert_eq!(send(&parts).unwrap(), parts);
    assert!(parts.files().contains(fingerprint(&grain).as_str()), "un projet l'emporte aussi");
    // Une variante que le fichier n'a pas ne passe pas.
    assert!(send(&with("absente")).unwrap_err().contains("ballons illisibles"));
    // Changer de variante change le son.
    let found = compare(&parts, &with("cca"), |_| false, |id| Ok(with("cca").folder(id).cloned())).unwrap();
    let speaker = found.iter().find(|i| i.key.kind == Family::Speakers).unwrap();
    assert_eq!((speaker.status, &speaker.parts[..]), (Status::Different, &["ballons"][..]));
}

/// Une boîte lue dans un GLL garde les angles du constructeur, se monte sous elle-même et
/// reste à relire : ses trous sont proposés.
#[test]
fn a_box_read_from_a_file_hangs_at_its_own_angles() {
    let splays = vec![0.0, 0.5, 1.0, 5.0];
    let new = NewSpeaker { total_vertical_angle: 80.0, ..new_speaker(1342.0, 434.0, 505.0, 0.0) };
    // Un dièdre impossible ne vient que d'une ferrure qui dépasse.
    let model = grappe_core::blank::array_box(&new, "Marque", splays.clone(), [90.0, 10.0], 35.0, None).unwrap();
    assert_eq!((model.mechanical.total_vertical_angle, model.brand.as_str(), model.to_confirm), (0.0, "Marque", true));
    assert_eq!((model.mechanical.splay_grid.clone(), model.acoustics.fs), (splays.clone(), 35.0));
    let rigged = model.rigging();
    assert!(grappe_rigging::speaker::check_joint(&rigged, &rigged).is_ok() && rigged.accept_below(&rigged, true).is_some());
    let curved = NewSpeaker { kind: SpeakerKind::ConstantCurvature, ..new };
    assert_eq!(grappe_core::blank::array_box(&curved, "", vec![30.0], [90.0, 30.0], 60.0, None).unwrap().acoustics.directivity_vertical, 30.0);
}

/// Le cadre d'un fichier garde ses trous, son poids et son centre de gravité ; il porte la
/// grappe, et sa charge admissible reste inconnue plutôt qu'inventée.
#[test]
fn a_frame_read_from_a_file_lifts_its_array() {
    use grappe_core::blank::{framed_bumper, FrameSheet};
    let on = grappe_core::blank::array_box(&new_speaker(1342.0, 434.0, 505.0, 0.0), "Marque", vec![0.0, 1.0], [90.0, 10.0], 35.0, None).unwrap();
    let twin = grappe_core::speaker::SpeakerModel { id: "jumelle".into(), ..on.clone() };
    let other = blank::speaker(&NewSpeaker { id: "autre".into(), ..new_speaker(700.0, 260.0, 380.0, 0.0) }).unwrap();
    let sheet = FrameSheet {
        pickups: vec![[300.0, 150.0], [-200.0, 150.0], [300.2, 150.0]], cg: Some([40.0, 60.0]), mass_kg: Some(72.0),
        size: Some(grappe_acoustics::gll::FrameSize { front: -300.0, rear: 500.0, top: 190.0, width: 955.0 }),
    };
    let b = framed_bumper("cadre", "Cadre", "Marque", &on, &[&twin, &other], &sheet).unwrap();
    // 4 mm de jour sous le bumper, et deux trous confondus n'en font qu'un.
    // Ses cotes sont celles de son dessin, pas celles de l'enceinte ; son milieu est 100 mm derrière
    // et ses trous se cotent toujours depuis celui de l'enceinte.
    assert_eq!((b.depth, b.width, b.offset_mm), (800.0, Some(955.0), 100.0));
    assert_eq!(b.rigging.shackle_holes, [[-200.0, 146.0], [300.0, 146.0]]);
    assert_eq!((b.height, b.brand.as_str(), b.to_confirm, b.rigging.wll_kg), (186.0, "Marque", true, None));
    let cad = b.cad.as_ref().unwrap();
    assert_eq!((cad.mass_kg, cad.cg_bumper().x, cad.cg_bumper().y), (72.0, 40.0, 56.0));
    let ids: Vec<_> = b.compatible_speakers.iter().map(|c| c.speaker_model_id.as_str()).collect();
    assert_eq!(ids, ["jumelle"], "celle dont les trous ne tombent pas en face n'y va pas");

    let cluster: Cluster = serde_json::from_value(serde_json::json!({
        "id": "g", "name": "g", "speakerModelIds": ["neuve", "jumelle"], "compartment": "flown", "joints": [{"splay": 1.0}],
        "imposedTilt": null, "pullBackAngle": null, "pullBackEnabled": false, "manualPullBackTensionN": null,
        "bumperModelId": "cadre", "bumperHeight": 0.0, "rigging": {"support": "auto", "points": 2, "barMountIndex": null},
    })).unwrap();
    b.check_closure(&on.rigging()).unwrap();
    let r = grappe_rigging::compute_cluster(&[on.rigging(), twin.rigging()], &cluster, &Settings::default(), &b, &[]);
    let r = r.unwrap_or_else(|e| panic!("{}", e.reason));
    assert_eq!((r.bumper_mass_kg, r.bumper_view.width_mm), (72.0, Some(955.0)));
    let points = r.bumper_view.rigging.unwrap().points;
    assert!(points.len() == 2 && points.iter().all(|p| p.wll_kg.is_none() && !p.overloaded && p.load_kg > 0.0));
    // Sans CMU, la fiche s'écrit sans elle et se relit pareil.
    let json = serde_json::to_value(&b).unwrap();
    assert!(json["rigging"].get("wllKg").is_none());
    assert_eq!(serde_json::from_value::<BumperModel>(json).unwrap(), b);

    // Rien que son nom : des trous dans son épaisseur, et pas de poids inventé.
    let bare = framed_bumper("cadre", "Cadre", "", &on, &[], &FrameSheet::default()).unwrap();
    assert!(bare.cad.is_none() && bare.rigging.shackle_holes.len() == 7);
}

/// Des boîtes de tailles différentes, reliées par leur fichier, se goupillent l'une sous l'autre ;
/// deux versions de la même gardent leur charnière au même endroit.
#[test]
fn boxes_that_share_a_joint_pin_together() {
    use grappe_core::blank::{array_box, SharedJoint};
    // Les cotes de trois tailles, dont une au dièdre faussé par une ferrure.
    let sizes = [new_speaker(1342.0, 434.0, 505.0, 0.0), new_speaker(1340.0, 356.0, 412.0, 9.7), new_speaker(731.0, 250.0, 502.0, 60.0)];
    let make = |new: &NewSpeaker, joint: Option<&SharedJoint>| array_box(new, "", vec![0.0, 5.0], [90.0, 10.0], 50.0, joint).unwrap();
    let check = |a: &grappe_core::speaker::SpeakerModel, b: &grappe_core::speaker::SpeakerModel| grappe_rigging::speaker::check_joint(&a.rigging(), &b.rigging());
    let apart = sizes.each_ref().map(|s| make(s, None));
    assert!(check(&apart[0], &apart[1]).is_err(), "sans jonction commune, rien ne tombe en face");
    let joint = SharedJoint::of(&sizes).unwrap();
    let together = sizes.each_ref().map(|s| make(s, Some(&joint)));
    for upper in &together {
        for lower in &together {
            check(upper, lower).unwrap();
        }
    }
    // Seule, elle garde sa propre proposition.
    let alone = make(&sizes[1], SharedJoint::of(&sizes[1..2]).as_ref());
    assert!((alone.mechanical.crown.splay0_angle - apart[1].mechanical.crown.splay0_angle).abs() < 1e-9);
    let holes = |m: &grappe_core::speaker::SpeakerModel| format!("{:?} {:?}", m.mechanical.anchor, m.mechanical.hinge);
    assert_eq!(holes(&alone), holes(&apart[1]));
    // Le verrou est recalculé : il retombe au même endroit, à l'arrondi près.
    assert!((alone.mechanical.latch.angle_deg - apart[1].mechanical.latch.angle_deg).abs() < 1e-3);

    // 12 mm de plus devant : la charnière recule d'autant depuis l'avant, et reste à la même
    // distance de l'arrière.
    let mut bulged = SharedJoint::of(&[new_speaker(1340.0, 356.0, 400.0, 10.0), sizes[1].clone()]).unwrap();
    let flat = make(&new_speaker(1340.0, 356.0, 400.0, 10.0), Some(&bulged));
    bulged.bulge_mm = 12.0;
    let round = make(&sizes[1], Some(&bulged));
    let from_back = |m: &grappe_core::speaker::SpeakerModel| m.mechanical.depth / 2.0 - m.mechanical.hinge.x;
    assert!((from_back(&flat) - from_back(&round)).abs() < 1e-9);
    check(&flat, &round).unwrap();
    check(&round, &flat).unwrap();
    assert!(SharedJoint::of(&[new_speaker(100.0, 50.0, 60.0, 0.0)]).is_none());
}
