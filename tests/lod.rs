use feta::{audit::Plan, inspect::part_bounds};
use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let scene = json!({"version":1,"name":"Paperweight","parts":[
        {"name":"stone","shape":{"type":"ellipsoid","center":[0,0.14,0],
        "radii":[0.15,0.12,0.15],"segments":96}},
        {"name":"base","shape":{"type":"box","center":[0,0.01,0],"size":[0.3,0.02,0.3]}}
    ]});
    fs::write(dir.path().join("scene.json"), scene.to_string()).unwrap();
    let mut plan = json!({"frame":"Metres, Y up","checks":[
        {"label":"Preserve parts","parts":"*","metric":"count","target":2,"tolerance":0,
         "basis":"One stone on one base"}
    ]});
    fs::write(dir.path().join("plan.json"), plan.to_string()).unwrap();
    plan["checks"][0]["target"] = json!(3);
    fs::write(dir.path().join("impossible.json"), plan.to_string()).unwrap();
    dir
}

fn run(dir: &Path, triangles: &str, bytes: &str, flags: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .args([
            "lod",
            "scene.json",
            "--triangles",
            triangles,
            "--bytes",
            bytes,
        ])
        .args(flags)
        .args(["-o", "levels"])
        .output()
        .unwrap()
}

// Count each instance, even when a shared index stream saves bytes.
fn count_triangles(glb: &[u8]) -> u64 {
    assert_eq!(&glb[..4], b"glTF");
    let size = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&glb[20..20 + size]).unwrap();
    let mut triangles = 0;
    for node in doc["nodes"].as_array().unwrap() {
        let mesh = &doc["meshes"][node["mesh"].as_u64().unwrap() as usize];
        for p in mesh["primitives"].as_array().unwrap() {
            let id = p["indices"].as_u64().unwrap() as usize;
            let n = doc["accessors"][id]["count"].as_u64().unwrap();
            assert_eq!(n % 3, 0);
            triangles += n / 3;
        }
    }
    triangles
}

#[test]
fn creates_audited_levels_with_matching_counts_and_original_part_names() {
    let temp = fixture();
    let dir = temp.path();
    let original = fs::read(dir.join("scene.json")).unwrap();
    let options = ["--levels", "2", "--audit", "plan.json", "--bake-size", "64"];
    let result = run(dir, "1800", "100000", &options);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let out = dir.join("levels");
    let manifest = fs::read(out.join("manifest.json")).unwrap();
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report, serde_json::from_slice::<Value>(&manifest).unwrap());
    let plan = Plan::parse(&fs::read_to_string(dir.join("plan.json")).unwrap()).unwrap();
    let levels = report["levels"].as_array().unwrap();
    assert_eq!(levels.len(), 2);
    let mut previous = 1801;
    for (i, level) in levels.iter().enumerate() {
        let name = format!("lod{i}.glb");
        assert_eq!(level["path"], name);
        let path = out.join(name);
        let glb = fs::read(&path).unwrap();
        let n = count_triangles(&glb);
        assert!(n > 12 && n < previous);
        previous = n;
        assert_eq!(level["triangles"], n);
        assert_eq!(level["bytes"], glb.len());
        assert!(glb.len() <= 100000);
        assert!(level["baked"].is_array());
        assert!(plan.inspect(&path).unwrap().pass);
        let mut names: Vec<_> = part_bounds(&path)
            .unwrap()
            .into_iter()
            .map(|p| p.name)
            .collect();
        names.sort();
        assert_eq!(names, ["base", "stone"]);
    }
    fs::write(out.join("lod0.glb"), b"existing edit").unwrap();
    reject(run(dir, "1800", "100000", &options));
    assert_eq!(fs::read(out.join("lod0.glb")).unwrap(), b"existing edit");
    assert_eq!(fs::read(out.join("manifest.json")).unwrap(), manifest);
    assert_eq!(fs::read(dir.join("scene.json")).unwrap(), original);
}

fn reject(result: Output) {
    assert!(!result.status.success());
    let error: Value = serde_json::from_slice(&result.stderr).unwrap();
    assert_eq!(error["ok"], false);
}

#[test]
fn impossible_budgets_failed_audits_and_invalid_flags_publish_nothing() {
    let temp = fixture();
    let dir = temp.path();
    let original = fs::read(dir.join("scene.json")).unwrap();
    for (n, bytes, flags) in [
        ("1", "100000", &[][..]),
        ("1800", "1", &[]),
        ("1800", "100000", &["--audit", "impossible.json"]),
        ("1800", "100000", &["--levels", "5"]),
        ("1800", "100000", &["--levels", "0"]),
        ("0", "100000", &[]),
        ("1800", "0", &[]),
        ("-1", "100000", &[]),
        ("1800", "100000", &["--invalid"]),
    ] {
        reject(run(dir, n, bytes, flags));
        assert!(!dir.join("levels").exists());
        assert_eq!(fs::read_dir(dir).unwrap().count(), 3);
        assert_eq!(fs::read(dir.join("scene.json")).unwrap(), original);
    }
}

#[test]
fn exact_limits_accept_a_box_without_removing_faces() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let scene = json!({"version":1,"name":"Plinth","parts":[
        {"name":"base","shape":{"type":"box","size":[0.4,0.1,0.4]}}
    ]});
    fs::write(dir.join("scene.json"), scene.to_string()).unwrap();
    let flags = ["--levels", "1"];
    let result = run(dir, "12", "100000", &flags);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let path = dir.join("levels/lod0.glb");
    let glb = fs::read(&path).unwrap();
    assert_eq!(count_triangles(&glb), 12);
    fs::rename(dir.join("levels"), dir.join("original")).unwrap();
    reject(run(dir, "12", &(glb.len() - 1).to_string(), &flags));
    assert!(!dir.join("levels").exists());
    let result = run(dir, "12", &glb.len().to_string(), &flags);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(fs::read(path).unwrap(), glb);
}

#[test]
fn deterministic_when_baking_is_disabled_and_rejects_repeat_flags() {
    let temp = fixture();
    let d = temp.path();
    for flags in [
        &["--bake-size", "1"][..],
        &["--bake-size", "257"],
        &["--levels", "1", "--levels", "2"],
    ] {
        reject(run(d, "1800", "100000", flags));
        assert!(!d.join("levels").exists());
    }
    let export = || {
        let result = run(d, "1800", "100000", &["--bake-size", "0"]);
        assert!(result.status.success());
        let j: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(j["levels"][0]["baked"], json!([]));
        fs::read(d.join("levels/lod0.glb")).unwrap()
    };
    let bytes = export();
    fs::rename(d.join("levels"), d.join("first")).unwrap();
    assert_eq!(export(), bytes);
}
