//! The motion editor hands native animation an editable plan over rest geometry.
use feta::inspect::part_bounds;
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

const ROTOR: &str = "Rotor</script><b>red</b>";

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let block = |name: &str, x: f64| json!({"name":name,"shape":{"type":"box","center":[x,0,0],"size":[0.25,0.25,0.25]}});
    let scene = json!({"version":1,"name":"Drive","parts":[
        block(ROTOR,0.),block("Rail",-1.),block("Pin*",1.)
    ]});
    let snapshot = json!({"scene":scene,"groups":{
        "turn":{"role":"assembly","members":["Rail",ROTOR]}
    }});
    fs::write(dir.path().join("scene.json"), scene.to_string()).unwrap();
    fs::write(dir.path().join("snapshot.json"), snapshot.to_string()).unwrap();
    dir
}

fn plan() -> Value {
    json!({"name":"Sweep","duration":1,"fps":8,"joints":[
        {"id":"turn","kind":"hinge","parts":["R*"],"except":["Rail"],
         "axis":[0,0,1],"pivot":[0,0,0],"ease":"smooth","limits":[0,90],"keys":[[0,0],[1,90]]},
        {"id":"extend","kind":"slider","parts":["part:Pin*"],"parent":"turn",
         "axis":[1,0,0],"drive":{"joint":"turn","ratio":0.005,"offset":0.05}}
    ],"checks":[{"kind":"travel","joint":"turn","min":90}]})
}

fn cli(dir: &Path, args: &str, ok: bool) -> Value {
    let result = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .env("FETA_UPDATE_CHECK", "0")
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(result.status.success(), ok, "{args}: {result:?}");
    serde_json::from_slice(if ok { &result.stdout } else { &result.stderr }).unwrap()
}

fn page(dir: &Path, source: &str) -> Value {
    let cmd = format!("animate {source} --editor edit.html");
    let report = cli(dir, &cmd, true);
    let html = fs::read_to_string(dir.join("edit.html")).unwrap();
    assert_eq!(report["editor"], "edit.html");
    assert_eq!(report["bytes"], html.len());
    assert!(!html.contains(ROTOR));
    assert!(!html.contains("<script src="));
    let (_, data) = html
        .split_once(r#"<script id="project" type="application/json">"#)
        .unwrap();
    let (data, _) = data.split_once("</script>").unwrap();
    assert!(!data.contains('<'));
    let doc: Value = serde_json::from_str(data).unwrap();
    let scene = &doc["scene"];
    let parts = scene["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 3);
    assert_eq!(report["parts"], parts.len());
    assert!(parts.iter().any(|part| part["name"] == ROTOR));
    // The driven slider already moves 0.05 m at t=0. It must start from rest here.
    let pin = parts.iter().find(|part| part["name"] == "Pin*").unwrap();
    assert!((pin["center"][0].as_f64().unwrap() - 1.).abs() < 1e-5);
    assert_eq!(scene.get("motion"), Some(&Value::Null));
    for field in ["vertices", "indices"] {
        assert!(!scene[field].as_str().unwrap().is_empty());
    }
    let plan = &doc["plan"];
    assert_eq!(report["joints"], plan["joints"].as_array().unwrap().len());
    assert_eq!(report["duration"].as_f64(), plan["duration"].as_f64());
    assert_eq!(report["fps"], plan["fps"]);
    plan.clone()
}

#[test]
fn empty_editor_starts_from_model_and_never_overwrites() {
    let tmp = fixture();
    let dir = tmp.path();
    let starter = page(dir, "scene.json");
    assert_eq!(starter["name"], "Motion");
    assert_eq!(starter["joints"], json!([]));
    assert_eq!(starter["fps"], 24);
    assert_eq!(starter["duration"].as_f64(), Some(3.));
    let old = fs::read(dir.join("edit.html")).unwrap();
    fs::write(dir.join("turn.json"), plan().to_string()).unwrap();
    cli(
        dir,
        "animate scene.json turn.json --editor edit.html",
        false,
    );
    assert!(old == fs::read(dir.join("edit.html")).unwrap());
}

#[test]
fn semantic_and_packed_sources_round_trip_checked_nested_motion() {
    for source in ["snapshot.json", "static.glb"] {
        let tmp = fixture();
        let dir = tmp.path();
        let mut expected = plan();
        if source == "snapshot.json" {
            expected["joints"][0]["parts"] = json!(["@turn"]);
            // The editor preserves authored order even when the child is listed first.
            expected["joints"].as_array_mut().unwrap().reverse();
        } else {
            cli(dir, "build scene.json -o static.glb", true);
        }
        fs::write(dir.join("turn.json"), expected.to_string()).unwrap();
        let saved = page(dir, &format!("{source} turn.json"));
        let i = usize::from(source == "snapshot.json");
        let hinge = &mut expected["joints"][i];
        hinge["parts"] = json!([format!("part:{ROTOR}")]);
        hinge.as_object_mut().unwrap().remove("except");
        assert_eq!(saved, expected);
        fs::write(dir.join("edited.json"), saved.to_string()).unwrap();
        cli(dir, &format!("animate {source} edited.json -o clip"), true);
        cli(dir, "pose clip/model.glb --time 1 -o end.glb", true);
        let bounds = part_bounds(&dir.join("end.glb")).unwrap();
        let pin = bounds.iter().find(|b| b.name == "Pin*").unwrap();
        // Translate by +0.5 along local X, then rotate 90 degrees around Z.
        assert!((pin.min[0] + pin.max[0]).abs() < 1e-5);
        assert!((pin.max[1] - 1.625).abs() < 1e-5);
        // Edits may change travel. The native solver must still enforce the original checks.
        let mut short = saved;
        short["joints"][i]["keys"][1][1] = json!(30);
        fs::write(dir.join("short.json"), short.to_string()).unwrap();
        cli(
            dir,
            &format!("animate {source} short.json -o rejected"),
            false,
        );
        assert!(dir.join("rejected/report.json").is_file());
        assert!(!dir.join("rejected/model.glb").exists());
        cli(dir, "animate clip/model.glb --editor baked.html", false);
        assert!(!dir.join("baked.html").exists());
    }
}

#[test]
fn invalid_rigs_and_incompatible_exports_leave_no_output() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut conflict = plan();
    conflict["joints"][1]["parts"] = json!([ROTOR]);
    let mut unknown = plan();
    unknown["joints"][0]["parts"] = json!(["Missing"]);
    let mut cycle = plan();
    cycle["joints"][0]["parent"] = json!("extend");
    let mut link = plan();
    link["joints"][1] = json!({"id":"rod","kind":"link","parts":["part:Pin*"],
        "pivot":[0,0,0],"end":[1,0,0]});
    let mut limited = plan();
    limited["joints"][0]["limits"] = json!([0, 25]);
    let file = dir.join("turn.json");
    fs::write(&file, plan().to_string()).unwrap();
    let count = || fs::read_dir(dir).unwrap().count();
    let before = count();
    let mut invalid = vec![conflict, unknown, cycle, link, limited];
    for key in [
        "dimensions",
        "repairs",
        "parameters",
        "edits",
        "constraints",
    ] {
        let mut value = plan();
        value[key] = if key == "parameters" {
            json!({"n":1})
        } else {
            json!([])
        };
        invalid.push(value);
    }
    for value in invalid {
        fs::write(&file, value.to_string()).unwrap();
        cli(dir, "animate scene.json turn.json --editor bad.html", false);
        assert_eq!(count(), before);
    }
    fs::write(&file, plan().to_string()).unwrap();
    for flags in [
        "--repair",
        "--set n=1",
        "--standard",
        "--fbx",
        "--editor other.html",
        "-o clip",
    ] {
        let cmd = format!("animate scene.json turn.json {flags} --editor bad.html");
        cli(dir, &cmd, false);
        assert_eq!(count(), before);
    }
    cli(dir, "animate scene.json --editor bad.json", false);
    assert_eq!(count(), before);
}

#[path = "motion_editor/demo.rs"]
mod demo;
