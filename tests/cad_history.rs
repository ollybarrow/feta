#[path = "cad_history/rebuild.rs"]
mod rebuild;

use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

const PLATE: &str = include_str!("../examples/cad/parametric-plate.json");

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("plate.json"), PLATE).unwrap();
    dir
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn cad(root: &Path, args: &str, ok: bool) -> Value {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_feta"));
    if args.starts_with("history ") || args.starts_with("edit ") {
        cmd.env("FETA_CAD_PYTHON", root.join("no-python"));
    }
    let out = cmd
        .current_dir(root)
        .arg("cad")
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args:?} {out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

#[test]
fn edits_keep_formulas_and_rollback_selects_a_replayable_prefix() {
    let dir = fixture();
    let root = dir.path();
    let edit = "edit plate.json --set width=120 --suppress rounds -o wide.json";
    cad(root, edit, true);
    cad(root, edit, false);
    let wide = read(&root.join("wide.json"));
    assert_eq!(
        wide["parameters"]["mount_x"],
        json!({"$sub":[{"$div":["$width",2]},"$edge_offset"]})
    );
    assert_eq!(wide["features"][0]["profile"]["size_mm"][0], "$width");
    let graph = cad(root, "history wide.json", true);
    assert_eq!(graph["parameters"]["mount_x"].as_f64(), Some(50.0));
    let rows = &graph["features"];
    assert_eq!(rows[2]["status"], "suppressed");
    assert_eq!(rows[4]["depends_on"], json!(["rounds", "boss"]));
    assert_eq!(rows[6]["resolved"]["center_mm"][0].as_f64(), Some(50.0));
    cad(
        root,
        "edit wide.json --enable rounds --through rounds -o prefix.json",
        true,
    );
    let prefix = cad(root, "history prefix.json", true);
    assert_eq!(prefix["outputs"], json!(["rounds"]));
    assert_eq!(prefix["features"].as_array().unwrap().len(), 3);
    assert_eq!(prefix["features"][2]["status"], "ready");
    assert_eq!(fs::read_to_string(root.join("plate.json")).unwrap(), PLATE);
}

#[test]
fn structural_edits_validate_the_final_dependency_order() {
    let dir = fixture();
    let root = dir.path();
    let apply = |edits: Value, ok| {
        fs::write(root.join("patch.json"), json!({"edits":edits}).to_string()).unwrap();
        cad(root, "edit plate.json --edits patch.json -o out.json", ok);
    };
    for edit in [
        json!({"op":"move","id":"pad","after":"rounds"}),
        json!({"op":"remove","id":"boss"}),
        json!({"op":"replace","id":"join","feature":{"id":"join","op":"union","target":"outline","tool":"boss"}}),
        json!({"op":"replace","id":"boss","feature":{"id":"new","op":"box","size_mm":[1,2,3]}}),
        json!({"op":"insert","after":"pad","feature":{"id":"pad","op":"box","size_mm":[1,2,3]}}),
        json!({"op":"outputs","ids":["outline"]}),
        json!({"op":"outputs","ids":["pad","pad"]}),
        json!({"op":"parameter","name":"width","value":"$mount_x"}),
    ] {
        apply(json!([edit]), false);
        assert!(!root.join("out.json").exists());
    }
    apply(
        json!([
            {"op":"parameter","name":"bevel","value":{"$div":["$thickness",8]}},
            {"op":"move","id":"boss","after":null},
            {"op":"remove","id":"rounds"},
            {"op":"insert","after":"pad","feature":{"id":"edges","op":"chamfer","target":"pad","distance_mm":"$bevel"}},
            {"op":"replace","id":"join","feature":{"id":"join","op":"union","target":"edges","tool":"boss"}},
            {"op":"outputs","ids":["join","mount_4"]}
        ]),
        true,
    );
    let graph = cad(root, "history out.json", true);
    assert_eq!(graph["features"][0]["id"], "boss");
    assert_eq!(
        graph["features"][3]["resolved"]["distance_mm"].as_f64(),
        Some(1.0)
    );
    assert_eq!(graph["features"][4]["depends_on"], json!(["edges", "boss"]));
    assert_eq!(graph["outputs"], json!(["join", "mount_4"]));
}

#[test]
fn guards_reject_invalid_parameters_and_unavailable_features_offline() {
    let dir = fixture();
    let root = dir.path();
    let mut design = read(&root.join("plate.json"));
    design["constraints"] =
        json!([{"label":"bore fits boss","left":"$bore","op":"<","right":"$boss_diameter"}]);
    fs::write(root.join("guarded.json"), design.to_string()).unwrap();
    let check = |flags: &str, ok| cad(root, &format!("history guarded.json {flags}"), ok);
    let fail = check("--set bore=34", false);
    assert!(fail["error"]["message"]
        .as_str()
        .unwrap()
        .contains("bore fits boss"));
    for flags in [
        "--set mount_x=1",
        "--set missing=10",
        "--set width=NaN",
        "--set width=92 --set width=80",
        "--suppress boss",
        "--suppress outline",
        "--through outline",
    ] {
        check(flags, false);
    }
    check("--suppress boss --suppress join", true);

    // Rollback is useful even when the tail of the history fails to resolve.
    design["features"][9]["diameter_mm"] = json!("$missing");
    fs::write(root.join("guarded.json"), design.to_string()).unwrap();
    check("", false);
    check("--through pad", true);
}

#[test]
fn pattern_counts_and_constraints_use_resolved_values() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut design = json!({
        "version":1,"name":"Pin strip","units":"mm",
        "parameters":{"pitch":{"$add":[0.1,0.2]},"n":4},
        "constraints":[{"label":"pitch matches grid","left":"$pitch","op":"==","right":0.3}],
        "features":[
            {"id":"pin","op":"cylinder","radius_mm":0.1,"height_mm":1},
            {"id":"row","op":"linear_pattern","target":"pin","count":"$n","step_mm":["$pitch",0,0]}
        ]
    });
    let write = |d: &Value| fs::write(root.join("row.json"), d.to_string()).unwrap();
    write(&design);
    let report = cad(root, "history row.json --set n=8", true);
    assert_eq!(report["outputs"], json!(["row"]));
    assert_eq!(report["features"][1]["resolved"]["count"], 8);
    assert_eq!(report["features"][1]["parameters"], json!(["n", "pitch"]));
    cad(root, "history row.json --set n=4.2", false);
    design["constraints"][0]["right"] = json!(0.31);
    write(&design);
    cad(root, "history row.json", false);
    write(&json!([
        1,
        "Bad",
        "mm",
        {},
        [],
        design["features"],
        ["row"]
    ]));
    cad(root, "history row.json", false);
}
