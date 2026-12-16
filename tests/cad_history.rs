use serde_json::{json, Value};
use std::{f64::consts::PI, fs, path::Path, process::Command};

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
#[ignore = "requires the optional Open CASCADE Python environment"]
fn rebuilt_plate_matches_analytic_volume_and_replays_at_the_pad() {
    let dir = fixture();
    let root = dir.path();
    let args = "rebuild plate.json --set width=120 --set bore=18 -o variant";
    cad(root, args, true);
    cad(root, args, false);
    let bundle = root.join("variant");
    let report = read(&bundle.join("history.json"));
    let part = &report["parts"][0];
    let pad = 120. * 60. * 8.;
    let rounded = pad - (4. - PI) * 8. * 8. * 8.;
    let expected = rounded + PI * (17. * 17. * 10. - 9. * 9. * 18. - 4. * 3.3 * 3.3 * 8.);
    assert!((part["volume_mm3"].as_f64().unwrap() - expected).abs() < 1e-5);
    assert!((part["bounds_mm"][0][0].as_f64().unwrap() + 60.).abs() < 1e-6);
    assert!(fs::read_to_string(bundle.join("model.step"))
        .unwrap()
        .contains("CYLINDRICAL_SURFACE"));
    assert!(fs::read(bundle.join("model.glb"))
        .unwrap()
        .starts_with(b"glTF"));
    assert!(fs::read(bundle.join("preview.png"))
        .unwrap()
        .starts_with(b"\x89PNG"));
    assert_eq!(
        read(&bundle.join("scene.json"))["parts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let replay = cad(
        root,
        "build variant/design.json --through pad -o pad.iges",
        true,
    );
    assert!((replay["parts"][0]["volume_mm3"].as_f64().unwrap() - pad).abs() < 1e-5);
}

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn failed_cut_reports_its_feature_and_leaves_no_bundle() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let design = json!({
        "version":1,"name":"Missed hole","units":"mm",
        "features":[
            {"id":"stock","op":"box","size_mm":[10,10,10]},
            {"id":"off_stock","op":"hole","target":"stock","diameter_mm":2,"center_mm":[30,0,0]}
        ]
    });
    fs::write(root.join("miss.json"), design.to_string()).unwrap();
    let err = cad(root, "rebuild miss.json -o bundle", false);
    assert!(err["error"]["message"]
        .as_str()
        .unwrap()
        .contains("off_stock"));
    assert!(!root.join("bundle").exists());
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

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn pulley_port_count_changes_cut_volume_without_changing_the_rim() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("pulley.json"),
        include_str!("../examples/cad/parametric-pulley.json"),
    )
    .unwrap();
    let model = cad(
        root,
        "build pulley.json --set port_count=8 -o wheel.step",
        true,
    );
    let turned = &model["features"][1];
    let body = &model["parts"][0];
    assert_eq!(model["features"][3]["solids"], 8);
    assert_eq!(body["solids"], 1);
    let removed = turned["volume_mm3"].as_f64().unwrap() - body["volume_mm3"].as_f64().unwrap();
    assert!((removed - 8. * PI * 25. * 6.).abs() < 1e-5);
    assert_eq!(turned["bounds_mm"], body["bounds_mm"]);
    cad(root, "history pulley.json --set port_count=20", false);
}
