use super::{example, near, PACK};
use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Cursor, Read},
};
use zip::ZipArchive;

#[test]
fn package_has_dimensioned_views_safe_names_and_net_material_cost() {
    let mut args = example(PACK);
    args["scene"]["parts"][0]["name"] = json!("=x, \"a\"/../../../escape");
    let out = run(&mut Session::default(), PACK, args).unwrap();
    assert_eq!(out["pass"], true);
    near(&out["bom"]["totalMassG"], 69.12);
    near(&out["bom"]["totalMaterialCost"], 0.27648);
    let bytes = STANDARD
        .decode(out["dataBase64"].as_str().unwrap())
        .unwrap();
    assert_eq!(out["bytes"], bytes.len());
    let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert!(zip
        .file_names()
        .map(Result::unwrap)
        .all(|name| !name.contains("..") && !name.contains("escape")));
    let mut read = |name: &str| {
        let mut data = Vec::new();
        zip.by_name(name).unwrap().read_to_end(&mut data).unwrap();
        data
    };
    assert!(read("assembly.pdf").starts_with(b"%PDF"));
    assert!(read("assembly.svg").starts_with(b"<svg"));
    assert!(read("parts/001.svg").starts_with(b"<svg"));
    assert!(read("model.glb").starts_with(b"glTF"));
    assert!(read("faceted.step").starts_with(b"ISO-10303-21;"));
    assert!(String::from_utf8(read("parts/001.dxf"))
        .unwrap()
        .contains("ENTITIES"));
    assert!(String::from_utf8(read("bom.csv"))
        .unwrap()
        .contains("\"'=x, \"\"a\"\"/"));
    let manifest: Value = serde_json::from_slice(&read("manifest.json")).unwrap();
    assert_eq!(manifest["reports"], out["reports"]);
    assert_eq!(manifest["bom"], out["bom"]);
    let mut loaded = Session::default();
    loaded
        .load(serde_json::from_slice(&read("scene.json")).unwrap())
        .unwrap();
}

#[test]
fn package_reports_failures_and_never_overwrites_files() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("plate.zip");
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":example(PACK)["scene"]})).unwrap();
    let args = json!({"path":file,"minWallMm":3.,"ifRevision":1});
    let out = run(&mut s, PACK, args.clone()).unwrap();
    assert_eq!(out["status"], "needs_review");
    assert_eq!(out["pass"], false);
    assert!(out.get("dataBase64").is_none());
    let mut zip = ZipArchive::new(fs::File::open(&file).unwrap()).unwrap();
    let mut signature = [0; 2];
    zip.by_name("model.3mf")
        .unwrap()
        .read_exact(&mut signature)
        .unwrap();
    assert_eq!(&signature, b"PK");
    drop(zip);
    let before = fs::read(&file).unwrap();
    assert!(run(&mut s, PACK, args).is_err());
    assert_eq!(before, fs::read(&file).unwrap());
    let invalid = dir.path().join("no.zip");
    assert!(run(&mut s, PACK, json!({"path":invalid,"pricePerKg":1})).is_err());
    assert!(run(&mut s, PACK, json!({"path":invalid,"ifRevision":0})).is_err());
    assert!(!invalid.exists());
    assert_eq!(s.revision, 1);
}
