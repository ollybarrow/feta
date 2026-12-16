//! Sketch solving, editing and diagnostics work before any geometry backend runs.
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn plate() -> Value {
    json!({
        "id":"outline","op":"sketch","require_fully_constrained":true,
        "points_mm":{"A":[1,1],"B":[37,-2],"C":[41,22],"D":[-1,21],"M":[19,8]},
        "profile":{"type":"polygon","points":["A","B","C","D"]},
        "holes":[{"type":"circle","center":"M","radius_mm":3}],
        "constraints":[
            {"type":"fix","points":["A"],"at_mm":[0,0]},
            {"type":"horizontal","points":["A","B"]},
            {"type":"vertical","points":["B","C"]},
            {"type":"horizontal","points":["C","D"]},
            {"type":"vertical","points":["D","A"]},
            {"type":"midpoint","points":["M","A","C"]},
            {"type":"delta_u","points":["A","B"],"value_mm":"$width","label":"width from parameter"},
            {"type":"delta_v","points":["B","C"],"value_mm":20}
        ]
    })
}

fn write(root: &Path, sketch: &Value) {
    let source = json!({
        "version":1,"name":"Plate","units":"mm","parameters":{"width":40},
        "features":[sketch,{"op":"extrude","id":"pad","sketch":"outline","distance_mm":5}]
    });
    fs::write(root.join("plate.json"), source.to_string()).unwrap();
}

fn cad(root: &Path, args: &str, ok: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(root)
        .env("FETA_CAD_PYTHON", root.join("no-python"))
        .arg("cad")
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args:?}: {out:?}");
    let report: Value = serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap();
    if ok {
        report["features"][0].clone()
    } else {
        report["error"]["message"].clone()
    }
}

fn point(p: &Value, u: f64, v: f64) {
    assert!((p[0].as_f64().unwrap() - u).abs() < 1e-6, "{p}");
    assert!((p[1].as_f64().unwrap() - v).abs() < 1e-6, "{p}");
}

#[test]
fn solved_profile_and_hole_regenerate_from_the_original_equations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, &plate());
    let row = cad(root, "solve plate.json --set width=60", true);
    let solver = &row["solver"];
    assert_eq!(solver["status"], "fully_constrained");
    assert_eq!(solver["degrees_of_freedom"], 0);
    assert_eq!(solver["rank"], 10);
    assert!(solver["max_residual"].as_f64().unwrap() <= 1e-8);
    point(&solver["points_mm"]["C"], 60., 20.);
    point(&row["resolved"]["profile"]["points_mm"][2], 60., 20.);
    point(&row["resolved"]["holes"][0]["center_mm"], 30., 10.);

    cad(root, "edit plate.json --set width=72 -o wide.json", true);
    let saved: Value = serde_json::from_slice(&fs::read(root.join("wide.json")).unwrap()).unwrap();
    assert_eq!(saved["features"][0], plate());
    let wide = cad(root, "history wide.json", true);
    point(&wide["solver"]["points_mm"]["M"], 36., 10.);
    let original = cad(root, "history plate.json", true);
    point(&original["solver"]["points_mm"]["M"], 20., 10.);
}

#[test]
fn signed_angles_select_the_correct_branch_and_redundancy_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let triangle = json!({
        "id":"outline","op":"sketch","require_fully_constrained":true,
        "points_mm":{"A":[0,0],"B":[10,0],"C":[6,-4]},
        "profile":{"type":"polygon","points":["A","B","C"]},
        "constraints":[
            {"type":"fix","points":["A"],"at_mm":[0,0]},
            {"type":"fix","points":["B"],"at_mm":[10,0]},
            {"type":"horizontal","points":["A","B"]},
            {"type":"distance","points":["A","C"],"value_mm":8},
            {"type":"angle","points":["A","B","A","C"],"value_deg":-60}
        ]
    });
    write(dir.path(), &triangle);
    let row = cad(dir.path(), "solve plate.json", true);
    assert_eq!(row["solver"]["rank"], 6);
    assert_eq!(row["solver"]["redundant_equations"], 1);
    point(&row["solver"]["points_mm"]["C"], 4., -48_f64.sqrt());
}

#[test]
fn free_height_is_reported_unless_full_constraint_is_required() {
    let dir = tempfile::tempdir().unwrap();
    let mut sketch = plate();
    sketch["constraints"].as_array_mut().unwrap().pop();
    sketch
        .as_object_mut()
        .unwrap()
        .remove("require_fully_constrained");
    write(dir.path(), &sketch);
    let row = cad(dir.path(), "solve plate.json", true);
    assert_eq!(row["solver"]["status"], "underconstrained");
    assert_eq!(row["solver"]["degrees_of_freedom"], 1);
    sketch["require_fully_constrained"] = json!(true);
    write(dir.path(), &sketch);
    cad(dir.path(), "solve plate.json", false);
}

#[test]
fn conflicts_identify_the_failing_dimension_and_invalid_edits_publish_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut sketch = plate();
    sketch["constraints"].as_array_mut().unwrap().push(
        json!({"type":"delta_u","points":["A","B"],"value_mm":15,"label":"width from fixture"}),
    );
    write(root, &sketch);
    let error = cad(root, "solve plate.json", false);
    assert!(error.as_str().unwrap().contains("width from"), "{error}");

    for (path, bad) in [
        ("/constraints/1/points/0", json!("missing")),
        ("/constraints/2/type", json!("unknown")),
        ("/constraints/3/points", json!(["A"])),
        (
            "/constraints/4",
            json!({"type":"perpendicular","points":["B","B","C","D"]}),
        ),
        ("/profile/points/0", json!("missing")),
        ("/holes/0/center", json!("missing")),
        ("/points_mm/M", json!([0, 1, 2])),
    ] {
        let mut broken = plate();
        broken["require_fully_constrained"] = json!(false);
        *broken.pointer_mut(path).unwrap() = bad;
        write(root, &broken);
        cad(root, "edit plate.json -o invalid.json", false);
        assert!(!root.join("invalid.json").exists());
    }
}

#[test]
fn circle_radius_follows_a_solved_rim_point() {
    let dir = tempfile::tempdir().unwrap();
    let mut sketch = json!({
        "id":"outline","op":"sketch","require_fully_constrained":true,
        "points_mm":{"O":[2,3],"R":[5,3]},
        "profile":{"type":"circle","center":"O","rim":"R"},
        "constraints":[
            {"type":"fix","points":["O"],"at_mm":[1,2]},
            {"type":"horizontal","points":["O","R"]},
            {"type":"distance","points":["O","R"],"value_mm":{"$div":["$width",2]}}
        ]
    });
    write(dir.path(), &sketch);
    let row = cad(dir.path(), "solve plate.json --set width=18", true);
    point(&row["resolved"]["profile"]["center_mm"], 1., 2.);
    assert!((row["resolved"]["profile"]["radius_mm"].as_f64().unwrap() - 9.).abs() < 1e-7);
    sketch["profile"]["radius_mm"] = json!(1);
    write(dir.path(), &sketch);
    cad(dir.path(), "solve plate.json", false);
}
