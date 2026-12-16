use feta::{
    animation, inspect::part_bounds, motion, operations::run, project::Snapshot, session::Session,
};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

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
fn penetration_thin_obstruction_and_trapped_slider_are_blocked() {
    let mut s = Session::default();
    let mut overlap = touching("lid");
    overlap["parts"][1]["shape"]["center"][1] = json!(0.011);
    let hit = run(
        &mut s,
        "exploded_view",
        json!({"scene":overlap,"anchor":"base"}),
    )
    .unwrap();
    blocked(&hit, "lid");
    // Both endpoints clear the foil. A continuous sweep must still reject the path.
    let foil = scene(vec![
        slab("foil", 0., 0.0173, 0.000025),
        slab("slider", 0., 0., 0.0001),
    ]);
    let args = json!({"scene":foil,"anchor":"foil","gapMm":80,"directions":{"slider":["+y"]}});
    blocked(&run(&mut s, "plan_disassembly", args).unwrap(), "slider");
    let trapped = scene(vec![
        slab("base", 0., -0.03, 0.01),
        slab("slider", 0., 0., 0.01),
        slab("stop", 0., 0.03, 0.01),
    ]);
    let mut args = json!({"scene":trapped,"anchor":"base","directions":{"slider":["-y","+y"],"stop":["+x"]},
        "before":[["slider","stop"]]});
    blocked(
        &run(&mut s, "exploded_view", args.clone()).unwrap(),
        "slider",
    );
    args["before"] = json!([["stop", "slider"]]);
    let released = run(&mut s, "plan_disassembly", args).unwrap();
    assert_eq!(released["pass"], true, "{released}");
    assert_eq!(released["steps"][1]["direction"], "+y");
}

#[test]
fn screw_can_pass_through_the_open_center_of_a_pattern() {
    // The pattern's bounding box overlaps the screw's path, its four posts do not.
    let posts = json!({"name":"base","shape":{"type":"radial_pattern","axis":[0,1,0],"count":4,
        "shape":{"type":"box","center":[0.04,0.04,0],"size":[0.01,0.01,0.01]}}});
    let source = scene(vec![posts, slab("screw", 0., 0., 0.01)]);
    let mut args = json!({"scene":source,"anchor":"base","directions":{"screw":["+y"]}});
    for infer in [true, false] {
        if !infer {
            args["fasteners"] = json!([]);
        }
        let plan = run(&mut Session::default(), "plan_disassembly", args.clone()).unwrap();
        assert_eq!(plan["pass"], true, "{plan}");
        assert_eq!(plan["steps"][0]["fastener"], infer);
    }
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

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn cli_bundle_animates_from_source_to_exploded_and_never_clobbers() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let output = root.join("out");
    let input = root.join("assembly.json");
    let lid = "lid</script><script>alert(1)</script>";
    let original = touching(lid).to_string();
    fs::write(&input, &original).unwrap();
    let invoke = |dir: &str, ok: bool| {
        let out = Command::new(env!("CARGO_BIN_EXE_feta"))
            .current_dir(root)
            .args([
                "disassemble",
                "assembly.json",
                "--anchor",
                "base",
                "--gap-mm",
                "8",
                "--direction",
                "+y",
                "-o",
                dir,
            ])
            .output()
            .unwrap();
        assert_eq!(out.status.success(), ok, "{out:?}");
    };
    invoke("out", true);
    assert_eq!(fs::read_to_string(&input).unwrap(), original);
    for file in [
        "source.json",
        "report.json",
        "exploded.json",
        "exploded.glb",
        "motion.json",
        "animated.glb",
        "viewer.html",
        "preview.png",
        "instructions.md",
        "rules.json",
    ] {
        assert!(output.join(file).metadata().unwrap().len() > 0, "{file}");
    }
    let report = read(&output.join("report.json"));
    assert_eq!(report["pass"], true);
    assert_eq!(report["steps"][0]["part"], lid);
    let dy = report["steps"][0]["offset"][1].as_f64().unwrap();
    assert!(dy >= 0.008 - 1e-7);
    for file in ["viewer.html", "instructions.md"] {
        assert!(!fs::read_to_string(output.join(file))
            .unwrap()
            .contains("</script><script>alert(1)"));
    }
    let clip = fs::read(output.join("animated.glb")).unwrap();
    let duration = read(&output.join("motion.json"))["duration"]
        .as_f64()
        .unwrap();
    let pose = root.join("pose.glb");
    let check_pose = |path: &Path, offset: f64| {
        let bounds = part_bounds(path).unwrap();
        let top = |name: &str| f64::from(bounds.iter().find(|b| b.name == name).unwrap().max[1]);
        close(top("base"), 0.01);
        close(top(lid), 0.014 + offset);
    };
    check_pose(&output.join("exploded.glb"), dy);
    for (time, offset) in [(0., 0.), (duration, dy)] {
        fs::write(&pose, animation::pose(&clip, time).unwrap()).unwrap();
        check_pose(&pose, offset);
    }
    fs::write(output.join("report.json"), "protected").unwrap();
    invoke("out", false);
    assert_eq!(
        fs::read_to_string(output.join("report.json")).unwrap(),
        "protected"
    );
    let mut overlap = touching("lid");
    overlap["parts"][1]["shape"]["center"][1] = json!(0.011);
    fs::write(&input, overlap.to_string()).unwrap();
    invoke("blocked", false);
    let failure = root.join("blocked");
    assert_eq!(read(&failure.join("report.json"))["pass"], false);
    for file in [
        "exploded.json",
        "exploded.glb",
        "animated.glb",
        "motion.json",
    ] {
        assert!(!failure.join(file).exists());
    }
}

#[test]
fn parked_parts_leave_clearance_for_the_entire_next_sweep() {
    // The second block passes through (50,0,0) mm halfway to its target.
    // Staging the first there would clear both endpoints but hit it in transit.
    let model = scene(vec![
        slab("base", -0.05, 0., 0.02),
        slab("first", 0., 0., 0.02),
        slab("second", 0.05, -0.03, 0.02),
    ]);
    let args = json!({"scene":model,"gapMm":50,"anchor":"base",
        "directions":{"first":["+x"],"second":["+y"]},"before":[["first","second"]],"progress":0.75});
    let mut session = Session::default();
    let out = run(&mut session, "exploded_view", args).unwrap();
    assert_eq!(out["pass"], true);
    let x = out["scene"]["parts"][1]["shape"]["center"][0]
        .as_f64()
        .unwrap();
    let y = out["scene"]["parts"][2]["shape"]["center"][1]
        .as_f64()
        .unwrap();
    close(x, 0.12);
    close(y, -0.005);
    assert_eq!(out["steps"][1]["direction"], "+y");
    session
        .load(serde_json::from_value(out["scene"].clone()).unwrap())
        .unwrap();
    assert_eq!(
        run(&mut session, "detect_interference", json!({})).unwrap()["count"],
        0
    );
}

#[test]
fn stacked_parts_share_an_axis_but_keep_individual_gaps() {
    let stack = scene(vec![
        slab("base", 0., 0., 0.02),
        slab("frame", 0., 0.02, 0.02),
        slab("lid", 0., 0.04, 0.02),
    ]);
    let mut s = Session::default();
    let view = run(
        &mut s,
        "exploded_view",
        json!({"scene":stack,"gapMm":6,"preferredDirection":"+y"}),
    )
    .unwrap();
    assert_eq!(view["anchor"], "base");
    assert_eq!(view["steps"][0]["part"], "lid");
    close(view["steps"][0]["offset"][1].as_f64().unwrap(), 0.012);
    close(view["steps"][1]["offset"][1].as_f64().unwrap(), 0.006);
    let conflict = json!({"scene":stack,"before":[["lid","frame"],["frame","lid"]]});
    assert!(run(&mut s, "plan_disassembly", conflict).is_err());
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
