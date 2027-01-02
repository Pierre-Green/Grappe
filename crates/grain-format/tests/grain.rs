//! Aller-retour, archives piégées et contrôles de sens.

use grain_format::{check, npy, pack, Grain, Limits, Severity};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Dossier temporaire, vidé à la fin.
struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("grain-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() { copy(&path, &target) } else { fs::copy(&path, &target).map(|_| ()).unwrap() }
    }
}

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

const ELEMENT: &[u8] = br#"{"grain_version": "0.1.0", "synthetic": true, "id": "a", "kind": "other"}"#;

fn manifest(files: &[(&str, &[u8])]) -> Value {
    let list: Vec<Value> = files.iter().map(|(n, b)| json!({"path": n, "size_bytes": b.len(), "sha256": hash(b)})).collect();
    json!({"format": "grain", "grain_version": "0.1.0", "id": "a", "name": "A", "version": "1.0.0",
        "synthetic": true, "data_license": null, "files": list})
}

fn zip(entries: &[(&str, &[u8], SimpleFileOptions)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes, options) in entries {
        zip.start_file(*name, *options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Une archive au manifeste juste, avec ces fichiers en plus d'element.json.
fn archive(extra: &[(&str, &[u8])]) -> Vec<u8> {
    let files = [&[("element.json", ELEMENT)], extra].concat();
    let manifest = manifest(&files).to_string();
    let plain = SimpleFileOptions::default();
    let mut entries = vec![("manifest.json", manifest.as_bytes(), plain)];
    entries.extend(files.iter().map(|(n, b)| (*n, *b, plain)));
    zip(&entries)
}

fn refused(bytes: Vec<u8>) -> String {
    Grain::open(Cursor::new(bytes)).err().expect("aurait dû être refusé")
}

/// Change toutes les occurrences d'un nom dans les octets de l'archive.
fn rename(mut bytes: Vec<u8>, from: &str, to: &str) -> Vec<u8> {
    assert_eq!(from.len(), to.len());
    let at: Vec<usize> = (0..bytes.len() - from.len()).filter(|&i| bytes[i..].starts_with(from.as_bytes())).collect();
    at.iter().for_each(|&i| bytes[i..i + to.len()].copy_from_slice(to.as_bytes()));
    bytes
}

#[test]
fn every_example_packs_without_error() {
    let temp = Temp::new("exemples");
    let folders = ["docs/grain/exemples", "docs/grain/sa303"].map(|d| fs::read_dir(root().join(d)).unwrap());
    let folders: Vec<PathBuf> = folders.into_iter().flatten().map(|e| e.unwrap().path()).filter(|p| p.is_dir()).collect();
    assert_eq!(folders.len(), 6);
    for folder in folders {
        let grain = pack(&folder, &temp.0.join("a.grain")).unwrap_or_else(|e| panic!("{} : {e}", folder.display()));
        assert!(check(&grain).iter().all(|f| f.severity == Severity::Unknown));
    }
}

#[test]
fn a_grain_comes_back_byte_for_byte() {
    let temp = Temp::new("retour");
    let source = root().join("docs/grain/exemples/enceinte");
    let mut grain = pack(&source, &temp.0.join("a.grain")).unwrap();
    let names: Vec<String> = grain.files().map(|(n, _)| n.to_string()).filter(|n| n != "manifest.json").collect();
    assert!(names.iter().filter(|n| n.starts_with("balloons/")).count() >= 4);
    for name in &names {
        assert_eq!(grain.read(name).unwrap(), fs::read(source.join(name)).unwrap(), "{name}");
    }
    // Refait à l'identique : mêmes octets, même empreinte.
    let again = pack(&source, &temp.0.join("b.grain")).unwrap();
    assert_eq!(fs::read(temp.0.join("a.grain")).unwrap(), fs::read(temp.0.join("b.grain")).unwrap());
    assert_eq!(grain.fingerprint(), again.fingerprint());
    assert!(!temp.0.join("a.grain.partiel").exists());
}

#[test]
fn the_fingerprint_ignores_compression_but_not_content() {
    let m = manifest(&[("element.json", ELEMENT)]).to_string();
    let with = |method| {
        let o = SimpleFileOptions::default().compression_method(method);
        let bytes = zip(&[("manifest.json", m.as_bytes(), o), ("element.json", ELEMENT, o)]);
        Grain::open(Cursor::new(bytes)).unwrap().fingerprint()
    };
    assert_eq!(with(CompressionMethod::Stored), with(CompressionMethod::Deflated));
    let other = Grain::open(Cursor::new(archive(&[("docs/a.md", b"x")]))).unwrap().fingerprint();
    assert_ne!(with(CompressionMethod::Stored), other);
}

#[test]
fn trapped_archives_are_refused() {
    assert!(Grain::open(Cursor::new(archive(&[("docs/a.md", b"x")]))).is_ok());

    for name in ["docs/../../a.md", "/docs/aaaaa.md", "docs/.aaaaaa.md", "docs/a\\..\\b.md", "docs/aaaaaa.exe", "C:/docs/aaa.md"] {
        assert!(refused(archive(&[(name, b"x")])).contains("chemin refusé"), "{name}");
    }
    assert!(refused(rename(archive(&[("docs/a.md", b"x"), ("docs/b.md", b"x")]), "docs/b.md", "docs/a.md")).contains("même nom"));
    assert!(refused(archive(&[("docs/a.md", b"x"), ("docs/A.md", b"x")])).contains("casse"));

    let plain = SimpleFileOptions::default();
    let good = manifest(&[("element.json", ELEMENT)]).to_string();
    let entry = |name, bytes| (name, bytes, plain);
    let base = [entry("manifest.json", good.as_bytes()), entry("element.json", ELEMENT)];

    // Un fichier de trop, un fichier en moins, pas de manifeste.
    assert!(refused(zip(&[&base[..], &[entry("docs/a.md", b"x")]].concat())).contains("pas au manifeste"));
    assert!(refused(zip(&base[..1])).contains("pas dans l'archive"));
    assert!(refused(zip(&base[1..])).contains("manifest.json"));
    assert!(refused(b"PK pas un zip".to_vec()).contains("archive"));

    // Contenu changé sans toucher à la taille.
    let changed = ELEMENT.to_ascii_lowercase().iter().map(|b| if *b == b'a' { b'b' } else { *b }).collect::<Vec<u8>>();
    assert!(refused(zip(&[base[0], entry("element.json", &changed)])).contains("empreinte"));

    // Lien symbolique.
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes, options) in base {
        writer.start_file(name, options).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.add_symlink("docs/a.md", "/etc/passwd", plain).unwrap();
    assert!(refused(writer.finish().unwrap().into_inner()).contains("fichier ordinaire"));

    // Clé en double, version future.
    let twice = good.replacen("{", r#"{"id": "b", "#, 1);
    assert!(refused(zip(&[entry("manifest.json", twice.as_bytes()), base[1]])).contains("double"));
    let future = good.replace("0.1.0", "9.0.0");
    assert!(refused(zip(&[entry("manifest.json", future.as_bytes()), base[1]])).contains("9.0.0"));
}

#[test]
fn a_zip_bomb_stops_at_the_announced_size() {
    // 20 Mo de zéros, annoncés pour dix octets.
    let zeros = vec![0u8; 20 << 20];
    let o = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut m = manifest(&[("element.json", ELEMENT), ("docs/a.txt", &zeros[..10])]);
    let bomb = zip(&[("manifest.json", m.to_string().as_bytes(), o), ("element.json", ELEMENT, o), ("docs/a.txt", &zeros, o)]);
    assert!(bomb.len() < 1 << 20);
    assert!(refused(bomb.clone()).contains("plus de 10 octets"));

    // Annoncés pour ce qu'ils sont : au-delà des limites, refusés sans être lus.
    m["files"][1]["size_bytes"] = json!(zeros.len());
    let honest = zip(&[("manifest.json", m.to_string().as_bytes(), o), ("element.json", ELEMENT, o), ("docs/a.txt", &zeros, o)]);
    let small = Limits { total_bytes: 1 << 20, ..Limits::default() };
    assert!(Grain::open_with(Cursor::new(honest), small).err().unwrap().contains("démesurée"));
    let few = Limits { files: 2, ..Limits::default() };
    assert!(Grain::open_with(Cursor::new(archive(&[("docs/a.md", b"x")])), few).err().unwrap().contains("plus de 2 fichiers"));
}

#[test]
fn a_3d_model_cannot_point_elsewhere() {
    let glb = |scene: &str| {
        let mut json = scene.as_bytes().to_vec();
        json.resize(json.len().next_multiple_of(4), b' ');
        let word = |n: usize| (n as u32).to_le_bytes();
        [&b"glTF"[..], &word(2), &word(20 + json.len()), &word(json.len()), b"JSON", &json].concat()
    };
    assert!(Grain::open(Cursor::new(archive(&[("geometry/a.glb", &glb(r#"{"buffers": [{"byteLength": 1}]}"#))]))).is_ok());
    for uri in ["https://example.com/a.bin", "../a.bin"] {
        let bytes = glb(&json!({"images": [{"uri": uri}]}).to_string());
        assert!(refused(archive(&[("geometry/a.glb", &bytes)])).contains("extérieur"));
    }
    assert!(refused(archive(&[("geometry/a.glb", b"glTF")])).contains("glTF"));
}

/// Modifie l'exemple d'enceinte et rend le message de refus de `pack`.
fn broken(name: &str, change: impl FnOnce(&Path, &mut Value)) -> String {
    let temp = Temp::new(name);
    let dir = temp.0.join("e");
    copy(&root().join("docs/grain/exemples/enceinte"), &dir);
    let file = dir.join("element.json");
    let mut element: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    change(&dir, &mut element);
    fs::write(&file, element.to_string()).unwrap();
    let out = temp.0.join("a.grain");
    let error = pack(&dir, &out).err().unwrap_or_else(|| panic!("{name} aurait dû être refusé"));
    // Un échec ne laisse rien derrière lui.
    assert!(!out.exists() && !temp.0.join("a.grain.partiel").exists());
    error
}

#[test]
fn contradictions_are_refused() {
    let sources = |e: &mut Value, i: usize, field: &str, v: Value| e["acoustic"]["sources"][i][field] = v;
    let cases: Vec<(&str, String)> = vec![
        ("contexte absent non déclaré", broken("contexte", |_, e| e["acoustic"]["sources"][0]["balloons"][0]["context"] = json!("absent"))),
        ("entrée absente non déclarée", broken("entree", |_, e| sources(e, 0, "input", json!("absente")))),
        ("n'est pas normalisé", broken("rotation", |_, e| sources(e, 0, "orientation_wxyz", json!([1, 0, 0, 0.1])))),
        ("est en double", broken("double", |_, e| sources(e, 0, "id", json!("hf")))),
        ("retire la source mf, qui n'existe pas", broken("variante", |_, e| e["variants"][2]["remove_sources"] = json!(["hf", "mf"]))),
        ("a la forme", broken("forme", |_, e| e["acoustic"]["sources"][0]["balloons"][0]["grid"]["roll_count"] = json!(6))),
        ("hors de la sphère", broken("sphere", |_, e| e["acoustic"]["sources"][0]["balloons"][0]["grid"]["polar_step_deg"] = json!(20))),
        ("n'est pas dans l'archive", broken("manquant", |d, _| fs::remove_file(d.join("limits/lf.json")).unwrap())),
        ("rien ne désigne ce fichier", broken("orphelin", |d, _| fs::write(d.join("balloons/x.npy"), npy::write_f64(&[1], &[0.0])).unwrap())),
        ("structure non conforme", broken("schema", |_, e| e["mechanical"]["mass_kg"] = json!("50 kg"))),
        ("synthetic diffère", broken("synthetique", |_, e| e["synthetic"] = json!(false))),
        ("ne correspondent pas", broken("coupe", |d, _| {
            let f = d.join("balloons/lf_left.npy");
            let bytes = fs::read(&f).unwrap();
            fs::write(&f, &bytes[..bytes.len() - 8]).unwrap();
        })),
    ];
    for (expected, error) in cases {
        assert!(error.contains(expected), "attendu « {expected} », obtenu : {error}");
    }
}

#[test]
fn missing_data_is_reported_never_filled_in() {
    let mut element: Value = serde_json::from_slice(ELEMENT).unwrap();
    element["mechanical"] = json!({"mass_kg": null});
    let element = element.to_string();
    let files: [(&str, &[u8]); 1] = [("element.json", element.as_bytes())];
    let o = SimpleFileOptions::default();
    let bytes = zip(&[("manifest.json", manifest(&files).to_string().as_bytes(), o), (files[0].0, files[0].1, o)]);
    let grain = Grain::open(Cursor::new(bytes)).unwrap();
    assert!(grain.element()["mechanical"]["mass_kg"].is_null());
    let said: Vec<String> = check(&grain).iter().map(ToString::to_string).collect();
    assert_eq!(said, ["manifest.json : data_license inconnu", "mechanical : cog_m inconnu", "mechanical : mass_kg inconnu"]);
}

#[test]
fn the_same_interface_type_has_one_definition() {
    for (folder, count) in [("docs/grain/sa303", 6), ("docs/grain/exemples", 3)] {
        let mut seen = std::collections::BTreeMap::new();
        let mut files = 0;
        for element in fs::read_dir(root().join(folder)).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()) {
            for file in fs::read_dir(element.join("interfaces")).unwrap().map(|e| e.unwrap().path()) {
                let content = fs::read(&file).unwrap();
                let name = file.file_name().unwrap().to_owned();
                assert_eq!(seen.entry(name).or_insert_with(|| content.clone()), &content, "{}", file.display());
                files += 1;
            }
        }
        assert_eq!(files, count);
    }
}
