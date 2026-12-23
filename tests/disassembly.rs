#[path = "disassembly/clearance.rs"]
mod clearance;
#[path = "disassembly/cli.rs"]
mod cli;
#[path = "disassembly/compare.rs"]
mod compare;
#[path = "disassembly/drop.rs"]
mod drop;
#[path = "disassembly/mount.rs"]
mod mount;

use feta::{motion, operations::run, project::Snapshot, session::Session};
use serde_json::{json, Value};

fn slab(name: &str, x: f64, y: f64, height: f64) -> Value {
    json!({"name":name,"shape":{"type":"box","center":[x,y,0],"size":[0.02,height,0.02]}})
}

fn scene(parts: Vec<Value>) -> Value {
    json!({"name":"Fixture","version":1,"parts":parts})
}

fn touching(lid: &str) -> Value {
    scene(vec![
        slab("base", 0., 0., 0.02),
        slab(lid, 0., 0.012, 0.004),
    ])
}

fn close(actual: f64, target: f64) {
    assert!((actual - target).abs() < 1e-6, "{actual} vs {target}");
}

fn blocked(result: &Value, part: &str) {
    assert_eq!(result["pass"], false, "{result}");
    assert!(
        result["blocked"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["part"] == part),
        "{result}"
    );
    assert!(result.get("scene").is_none() && result.get("motion").is_none());
}

#[test]
fn touching_lid_clears_the_anchor_without_editing_the_session() {
    let mut s = Session::default();
    s.load(serde_json::from_value(touching("lid")).unwrap())
        .unwrap();
    let original = s.scene();
    let revision = s.revision;
    let mut args =
        json!({"anchor":"base","gapMm":12,"preferredDirection":"+y","ifRevision":revision});
    let plan = run(&mut s, "plan_disassembly", args.clone()).unwrap();
    assert_eq!(plan["pass"], true);
    assert_eq!(plan["anchor"], "base");
    assert!(plan.get("scene").is_none());
    assert_eq!(plan["steps"].as_array().unwrap().len(), 1);
    let step = &plan["steps"][0];
    assert_eq!(step["part"], "lid");
    assert_eq!(step["direction"], "+y");
    let dy = step["offset"][1].as_f64().unwrap();
    assert!(dy >= 0.012 - 1e-7);
    close(step["distanceMm"].as_f64().unwrap(), dy * 1000.);
    for progress in [0., 0.5, 1.] {
        args["progress"] = json!(progress);
        let result = run(&mut s, "exploded_view", args.clone()).unwrap();
        let mut pose = Session::default();
        pose.load(serde_json::from_value(result["scene"].clone()).unwrap())
            .unwrap();
        for m in pose.meshes() {
            let bottom = m
                .positions
                .iter()
                .map(|p| f64::from(p[1]))
                .fold(f64::INFINITY, f64::min);
            close(
                bottom,
                if m.name == "base" {
                    -0.01
                } else {
                    0.01 + progress * dy
                },
            );
        }
    }
    assert!(run(&mut s, "plan_disassembly", args.clone()).is_err());
    args["ifRevision"] = json!(revision + 1);
    assert_eq!(
        run(&mut s, "exploded_view", args).unwrap_err().code,
        "revision_conflict"
    );
    assert_eq!(s.revision, revision);
    assert_eq!(s.scene(), original);
}

#[test]
fn literal_part_names_precedence_and_fastener_classification_survive_animation() {
    let source = scene(vec![
        slab("base", 0., 0., 0.01),
        slab("lid*", -0.03, 0., 0.01),
        slab("lid-aux", 0.03, 0., 0.01),
    ]);
    let args = json!({"scene":source,"anchor":"base","fasteners":["lid-aux"],
        "directions":{"lid*":["+y"],"lid-aux":["-x"]},"before":[["lid*","lid-aux"]]});
    let mut s = Session::default();
    let mut valid = args.clone();
    valid["directions"]["lid-aux"] = json!(["+x"]);
    let plan = run(&mut s, "plan_disassembly", valid).unwrap();
    assert_eq!(plan["pass"], true, "{plan}");
    let steps = &plan["steps"];
    assert_eq!(steps[0]["part"], "lid*");
    assert_eq!(steps[0]["fastener"], false);
    assert_eq!(steps[1]["part"], "lid-aux");
    assert_eq!(steps[1]["fastener"], true);
    assert_eq!(steps[1]["direction"], "+x");
    let original = Snapshot {
        scene: serde_json::from_value(source).unwrap(),
        groups: Default::default(),
    };
    let clip =
        motion::animate(&original, &plan["motion"], &Default::default(), false, true).unwrap();
    assert!(clip.model.is_some());
    // A single allowed direction cannot be silently replaced by another one.
    blocked(&run(&mut s, "exploded_view", args).unwrap(), "lid-aux");
    assert_eq!(s.revision, 0);
}

#[test]
fn rejects_malformed_rules_and_unsupported_scenes() {
    let mut s = Session::default();
    s.load(serde_json::from_value(touching("lid")).unwrap())
        .unwrap();
    let original = s.scene();
    let mut open = touching("lid");
    open["parts"][1]["shape"] =
        json!({"type":"mesh","positions":[[0,0,0],[1,0,0],[0,1,0]],"indices":[0,1,2]});
    let crowded = scene(
        (0..121)
            .map(|n| slab(&format!("p{n}"), 0.03 * f64::from(n), 0., 0.01))
            .collect(),
    );
    for args in [
        json!({"gapMm":0}),
        json!({"anchor":"absent"}),
        json!({"progress":1.01}),
        json!({"directions":{"lid":["y"]}}),
        json!({"before":[["unknown","lid"]]}),
        json!({"scene":scene(vec![slab("only",0.,0.,0.01)])}),
        json!({"scene":crowded}),
        json!({"scene":open}),
    ] {
        assert!(
            run(&mut s, "exploded_view", args.clone()).is_err(),
            "{args}"
        );
    }
    assert_eq!(s.revision, 1);
    assert_eq!(s.scene(), original);
}

#[test]
fn speaker_example_extracts_screws_through_bores_before_the_lid() {
    let source: Value =
        serde_json::from_str(include_str!("../examples/disassembly/scene.json")).unwrap();
    let mut rules: Value =
        serde_json::from_str(include_str!("../examples/disassembly/rules.json")).unwrap();
    rules["scene"] = source;
    let v = run(&mut Session::default(), "plan_disassembly", rules).unwrap();
    assert_eq!(v["pass"], true, "{v}");
    let steps = v["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 8);
    assert!(steps[..3].iter().all(|step| step["fastener"] == true));
    assert!(steps.iter().all(|step| step["direction"] == "+y"));
    assert_eq!(steps[3]["part"], "lid");
    assert_eq!(v["motion"]["duration"], 4.);
}
