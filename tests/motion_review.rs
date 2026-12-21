//! Review a blocked move and its correction without publishing the blocked animation.
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

const LOAD: &str = "Load</script><b>part</b>";

fn write(dir: &Path, name: &str, data: &Value) {
    fs::write(dir.join(name), data.to_string()).unwrap();
}

fn read(dir: &Path, name: &str) -> Value {
    serde_json::from_slice(&fs::read(dir.join(name)).unwrap()).unwrap()
}

fn run(dir: &Path, args: &str, ok: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .env("FETA_UPDATE_CHECK", "0")
        .current_dir(dir)
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args}: {out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

fn plan() -> Value {
    json!({"name":"Cross","duration":1,"fps":1,"joints":[
        {"id":"move","kind":"slider","parts":["Load*"],"axis":[1,0,0],
         "keys":[[0,0],[1,1]],"ease":"smooth"}
    ],"checks":[
        {"kind":"travel","joint":"move","min":1},
        {"kind":"clearance","a":["Load*"],"b":["Gate"],"min":0.075,"probe":0.2}
    ]})
}

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let block = |name: &str, x: f64| {
        json!({"name":name,"shape":{
            "type":"box","center":[x,0,0],"size":[0.2,0.2,0.2]
        }})
    };
    let scene = json!({"version":1,"name":"Cell","parts":[block(LOAD,0.),block("Gate",0.5)]});
    write(tmp.path(), "scene.json", &scene);
    write(tmp.path(), "plan.json", &plan());
    tmp
}

#[test]
fn substeps_follow_baked_motion_and_retain_witnesses_on_both_sides_of_contact() {
    for source in ["scene.json", "static.glb"] {
        let tmp = fixture();
        let dir = tmp.path();
        if source == "static.glb" {
            run(dir, "build scene.json -o static.glb", true);
        }
        let command = format!("review-motion {source} plan.json");
        let coarse = run(dir, &format!("{command} -o coarse"), true);
        assert_eq!(coarse["clearancePass"], true);
        assert_eq!(coarse["sampleCount"], 2);
        let report = read(dir, "coarse/report.json");
        assert_eq!(report["tracks"][0]["samples"], json!([null, null]));
        assert_eq!(report["tracks"][0].get("closestIndex"), Some(&Value::Null));
        assert!(!dir.join("coarse/alternative.json").exists());

        let fine = run(dir, &format!("{command} --substeps 4 -o fine"), true);
        assert_eq!(fine["clearancePass"], false);
        assert_eq!(fine["sampleCount"], 5);
        let report = read(dir, "fine/report.json");
        assert_eq!(report["times"], json!([0., 0.25, 0.5, 0.75, 1.]));
        let track = &report["tracks"][0];
        assert_eq!(track["checkIndex"], 1);
        assert_eq!(track["closestIndex"], 2);
        assert_eq!(track["violations"], json!([{"first":1,"last":3,"worst":2}]));
        let contact = &track["samples"][2];
        assert_eq!(contact["distance"].as_f64(), Some(0.));
        assert_eq!(contact["a"], LOAD);
        assert_eq!(contact["b"], "Gate");
        // At 1 fps, easing has already been baked at the endpoints. Applying it
        // again at t=0.25 would put the load at x=0.15625 instead of x=0.25.
        for (index, a, b) in [(1, 0.35, 0.4), (3, 0.65, 0.6)] {
            let sample = &track["samples"][index];
            assert_eq!(sample["pass"], false);
            assert!((sample["distance"].as_f64().unwrap() - 0.05).abs() < 2e-5);
            let points = &sample["points"];
            assert!((points[0][0].as_f64().unwrap() - a).abs() < 2e-5);
            assert!((points[1][0].as_f64().unwrap() - b).abs() < 2e-5);
        }
        assert!(!dir.join("fine/model.glb").exists());
    }
}

#[test]
fn comparison_embeds_both_plans_and_preserves_authored_subframe_keys_for_replay() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut lifted = plan();
    lifted["checks"][0]["min"] = json!(1.0); // Browser JSON normalizes whole numbers.
    lifted["joints"][0]["parent"] = json!("lift");
    lifted["joints"][0]["ease"] = json!("linear");
    lifted["joints"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"lift","kind":"slider","axis":[0,1,0],
        "keys":[[0,0],[0.25,0.3],[0.75,0.3],[1,0]]}));
    write(dir, "lift.json", &lifted);
    let args = "review-motion scene.json plan.json --compare lift.json --substeps 2 -o out";
    let result = run(dir, args, true);
    assert_eq!(result["clearancePass"], false);
    assert_eq!(result["comparisonPass"], true);
    let report = read(dir, "out/comparison.json");
    assert_eq!(
        report["times"],
        json!([0., 0.125, 0.25, 0.5, 0.75, 0.875, 1.])
    );
    let track = &report["tracks"][0];
    assert_eq!(track["violations"], json!([]));
    assert_eq!(track["closestIndex"], 3);
    let gap = track["samples"][3]["distance"].as_f64().unwrap();
    assert!((gap - 0.1).abs() < 2e-5);
    for file in ["out/motion.json", "out/alternative.json"] {
        let saved = read(dir, file);
        assert_eq!(saved["checks"], plan()["checks"]);
        assert_eq!(saved["joints"][0]["parts"], json!([format!("part:{LOAD}")]));
    }
    let html = fs::read_to_string(dir.join("out/review.html")).unwrap();
    assert!(!html.contains(LOAD));
    assert!(!html.contains("<script src="));
    let (_, rest) = html
        .split_once(r#"<script id="project" type="application/json">"#)
        .unwrap();
    let embedded: Value = serde_json::from_str(rest.split_once("</script>").unwrap().0).unwrap();
    assert_eq!(embedded["plan"], read(dir, "out/motion.json"));
    assert_eq!(embedded["review"]["report"], read(dir, "out/report.json"));
    assert_eq!(embedded["review"]["alternative"]["report"], report);
    assert_eq!(
        embedded["review"]["alternative"]["plan"],
        read(dir, "out/alternative.json")
    );
    run(dir, args, false);
    let unchanged = fs::read_to_string(dir.join("out/review.html")).unwrap();
    assert_eq!(unchanged, html);
    let replay = "animate scene.json out/alternative.json -o replay";
    run(dir, replay, true);
    assert_eq!(read(dir, "replay/report.json")["pass"], true);
}

#[test]
fn invalid_requests_do_not_create_partial_reviews() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut changed = plan();
    changed["checks"][1]["min"] = json!(0.);
    write(dir, "different.json", &changed);
    for flag in [
        "--compare different.json",
        "--substeps 0",
        "--substeps 17",
        "--substeps 1.5",
    ] {
        run(
            dir,
            &format!("review-motion scene.json plan.json {flag} -o bad"),
            false,
        );
        assert!(!dir.join("bad").exists());
    }
    let mut overlap = plan();
    overlap["checks"][1]["b"] = json!(["Load*"]);
    let mut missing = plan();
    missing["checks"].as_array_mut().unwrap().pop();
    let mut invalid = plan();
    invalid["checks"][1]["probe"] = json!(0.01);
    for data in [overlap, missing, invalid] {
        write(dir, "bad.json", &data);
        run(dir, "review-motion scene.json bad.json -o bad", false);
        assert!(!dir.join("bad").exists());
    }
}

#[test]
fn hinge_contacts_separated_by_a_clear_sample_form_distinct_runs() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut swings = plan();
    swings["joints"][0] = json!({"id":"move","kind":"hinge","parts":["Load*"],
        "axis":[0,0,1],"pivot":[0.25,0.25,0],"keys":[[0,90],[0.5,0],[1,90]]});
    swings["checks"][1]["min"] = json!(0.);
    write(dir, "swing.json", &swings);
    run(dir, "review-motion scene.json swing.json -o out", true);
    let report = read(dir, "out/report.json");
    assert_eq!(
        report["tracks"][0]["violations"],
        json!([
            {"first":0,"last":0,"worst":0},{"first":2,"last":2,"worst":2}
        ])
    );
}
