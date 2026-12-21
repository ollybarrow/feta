//! Check the joint path at collision times, including times absent from the frame grid.
use feta::{animation::pose, inspect::part_bounds};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

#[path = "joint_path/failures.rs"]
mod failures;
#[path = "joint_path/goals.rs"]
mod goals;
#[path = "joint_path/hinge.rs"]
mod hinge;
#[path = "joint_path/timing.rs"]
mod timing;

fn run(dir: &Path, args: &str, ok: bool) {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .env("FETA_UPDATE_CHECK", "0")
        .current_dir(dir)
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args}: {out:?}");
}

fn read(dir: &Path, file: &str) -> Value {
    serde_json::from_slice(&fs::read(dir.join(file)).unwrap()).unwrap()
}

fn write(dir: &Path, file: &str, data: &Value) {
    fs::write(dir.join(file), data.to_string()).unwrap();
}

fn slides() -> Value {
    json!({"controls":["feed","lift"],"plan":{
        "name":"Transfer","duration":1,"fps":1,"joints":[
            {"id":"feed","kind":"slider","axis":[1,0,0],"limits":[0,1],"keys":[[0,0],[1,1]]},
            {"id":"lift","kind":"slider","axis":[0,1,0],"limits":[0,0.25],
             "parts":["Tool"],"parent":"feed","keys":[[0,0]]}
        ],"checks":[{"kind":"clearance","a":["Tool"],"b":["Post"],"min":0.01}]
    }})
}

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let cell = json!({"version":1,"unit":"mm","name":"Transfer","parts":[
        {"name":"Tool","shape":{"type":"box","size":[20,20,20]}},
        {"name":"Post","shape":{"type":"box","size":[20,20,20],"center":[375,0,0]}}
    ]});
    write(tmp.path(), "cell.json", &cell);
    write(tmp.path(), "request.json", &slides());
    tmp
}

fn keys(plan: &Value, name: &str) -> Vec<[f64; 2]> {
    let mut joints = plan["joints"].as_array().unwrap().iter();
    let joint = joints.find(|j| j["id"] == name).unwrap();
    assert_ne!(joint["ease"], "smooth");
    serde_json::from_value(joint["keys"].clone()).unwrap()
}

fn crossing(keys: &[[f64; 2]], value: f64) -> f64 {
    for w in keys.windows(2) {
        let ([start, a], [end, b]) = (w[0], w[1]);
        if a <= value && value < b {
            return start + (end - start) * (value - a) / (b - a);
        }
    }
    panic!("did not cross {value} in {keys:?}")
}

fn center(dir: &Path, time: f64, name: &str) -> [f64; 3] {
    let clip = fs::read(dir.join("out/model.glb")).unwrap();
    let file = dir.join("posed.glb");
    fs::write(&file, pose(&clip, time).unwrap()).unwrap();
    let parts = part_bounds(&file).unwrap();
    let part = parts.iter().find(|part| part.name == name).unwrap();
    std::array::from_fn(|i| f64::from(part.min[i] + part.max[i]) / 2.)
}

fn solved(dir: &Path, source: &str, status: &str) -> Value {
    let command = format!("route-joints {source} request.json --review -o out");
    run(dir, &command, true);
    let report = read(dir, "out/report.json");
    assert_eq!(report["pass"], true);
    assert_eq!(report["status"], status);
    let plan = read(dir, "out/motion.json");
    assert_eq!(plan["checks"], read(dir, "request.json")["plan"]["checks"]);
    assert_eq!(read(dir, "out/checks.json")["pass"], true);

    let html = fs::read_to_string(dir.join("out/review.html")).unwrap();
    let (_, data) = html
        .split_once(r#"<script id="project" type="application/json">"#)
        .unwrap();
    let project: Value = serde_json::from_str(data.split_once("</script>").unwrap().0).unwrap();
    assert_eq!(project["plan"], read(dir, "out/seed.json"));
    let alt = &project["review"]["alternative"];
    assert_eq!(alt["report"]["clearancePass"], true);
    assert_eq!(alt["plan"], plan);

    run(
        dir,
        &format!("animate {source} out/motion.json -o replay"),
        true,
    );
    let clip = fs::read(dir.join("out/model.glb")).unwrap();
    assert_eq!(fs::read(dir.join("replay/model.glb")).unwrap(), clip);
    run(dir, &command, false);
    assert_eq!(fs::read(dir.join("out/model.glb")).unwrap(), clip);
    plan
}

#[test]
fn detours_around_contact_hidden_between_review_samples_and_replays() {
    for source in ["cell.json", "cell.glb"] {
        let tmp = fixture();
        let dir = tmp.path();
        if source == "cell.glb" {
            run(dir, "build cell.json -o cell.glb", true);
        }
        let plan = solved(dir, source, "routed");
        // The original clip hits the post at 3/8 s. Quarter steps miss it.
        let cmd = format!("review-motion {source} out/seed.json --substeps");
        run(dir, &format!("{cmd} 4 -o coarse"), true);
        run(dir, &format!("{cmd} 8 -o fine"), true);
        assert_eq!(read(dir, "coarse/report.json")["clearancePass"], true);
        let fine = read(dir, "fine/report.json");
        assert_eq!(fine["clearancePass"], false);
        assert_eq!(fine["tracks"][0]["closestIndex"], 3);
        let time = crossing(&keys(&plan, "feed"), 0.375);
        let [x, y, z] = center(dir, time, "Tool");
        assert!((x - 0.375).abs() < 2e-5 && z.abs() < 2e-5);
        // Two half-widths plus 10 mm clearance.
        assert!((0.03 - 2e-5..=0.25 + 2e-5).contains(&y));
        for t in [0., 1.] {
            let [x, y, _] = center(dir, t, "Tool");
            assert!((x - t).abs() < 2e-5 && y.abs() < 2e-5);
        }
        let repeat = format!("route-joints {source} request.json -o repeat");
        run(dir, &repeat, true);
        assert_eq!(read(dir, "repeat/motion.json"), plan);
    }
}

#[test]
fn a_clear_lane_requires_no_detour() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut spec = slides();
    spec["plan"]["joints"][1]["keys"] = json!([[0, 0.12]]);
    write(dir, "request.json", &spec);
    solved(dir, "cell.json", "direct");
    let [x, y, _] = center(dir, 0.375, "Tool");
    assert!((x - 0.375).abs() < 2e-5 && (y - 0.12).abs() < 2e-5);
}

#[test]
fn both_sides_of_a_clearance_pair_can_move_on_different_branches() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut spec = slides();
    spec["plan"]["joints"][0]["parts"] = json!(["Tool"]);
    spec["plan"]["joints"][1] = json!({
        "id":"lift","kind":"slider","axis":[0,1,0],"parts":["Post"],
        "limits":[-0.375,0.625],"keys":[[0,-0.375],[1,0.625]]
    });
    write(dir, "request.json", &spec);
    let plan = solved(dir, "cell.json", "routed");
    // The two cubes would reach the intersection together at 0.375 s.
    let t = crossing(&keys(&plan, "feed"), 0.375);
    let tool = center(dir, t, "Tool");
    let post = center(dir, t, "Post");
    assert!((tool[0] - post[0]).abs() < 2e-5);
    assert!((tool[1] - post[1]).abs() >= 0.03 - 2e-5);
    assert!((center(dir, 0., "Post")[1] + 0.375).abs() < 2e-5);
    assert!((center(dir, 1., "Post")[1] - 0.625).abs() < 2e-5);
}

#[test]
fn optional_smooth_timing_is_shared_across_the_detour() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut spec = slides();
    spec["ease"] = json!("smooth");
    spec["plan"]["fps"] = json!(12);
    write(dir, "request.json", &spec);
    let plan = solved(dir, "cell.json", "routed");
    assert!(plan["joints"]
        .as_array()
        .unwrap()
        .iter()
        .all(|j| j["ease"] == "smooth"));
    let [feed, lift] = [0, 1].map(|i: usize| &plan["joints"][i]["keys"][1]);
    assert_eq!(feed[0], lift[0]);
    let t = feed[0].as_f64().unwrap();
    let [x, y, _] = center(dir, t, "Tool");
    assert!((x - feed[1].as_f64().unwrap()).abs() < 2e-5);
    assert!(y > 0. && (y - lift[1].as_f64().unwrap()).abs() < 2e-5);
}
