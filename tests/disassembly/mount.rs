use super::{blocked, close, scene, slab, touching};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::{fs, process::Command};

#[test]
fn lift_and_approach_clear_all_fixed_parts_and_finish_at_rest() {
    // The displaced post is above the base and extends 20 mm further forward.
    // Both transfer legs must account for it, even though the lid lifts freely.
    let mut post = slab("post", 0.03, 0.03, 0.02);
    post["shape"]["center"][2] = json!(0.02);
    let assembly = scene(vec![
        slab("base", 0., 0., 0.02),
        slab("lid", 0., 0.012, 0.004),
        post,
    ]);
    let mut s = Session::default();
    s.load(serde_json::from_value(assembly).unwrap()).unwrap();
    let rest = s.scene();
    let revision = s.revision;
    let mut args = json!({"anchor":"base","before":[["lid","post"]],
        "directions":{"lid":["+y"]},"progress":0.5});
    let plain = run(&mut s, "exploded_view", args.clone()).unwrap();
    assert!(plain.get("mount").is_none());
    args["mount"] = json!({"part":"lid","heightMm":900});
    let mut staged = run(&mut s, "exploded_view", args).unwrap();
    let mount = staged.as_object_mut().unwrap().remove("mount").unwrap();
    assert_eq!(staged, plain);
    assert_eq!(staged["steps"][0]["part"], "lid");
    assert_eq!(staged["steps"][0]["direction"], "+y");
    assert_eq!(mount["part"], "lid");
    assert_eq!(mount["ridge"], false);
    let [start, raised, above, seated]: [[f64; 3]; 4] =
        serde_json::from_value(mount["offsetsM"].clone()).unwrap();
    let floor = mount["room"]["floor"].as_f64().unwrap();
    close(floor, 0.012 - 0.900);
    close(0.010 + start[1], floor);
    for offset in [start, raised, above, seated] {
        assert_eq!(offset[0], 0.);
    }
    assert!(raised[1] > start[1]);
    assert_eq!(start[2], raised[2]);
    assert_eq!(raised[1], above[1]);
    assert_eq!(above[2], 0.);
    assert_eq!(seated, [0.; 3]);
    // Measured in metres from the known box limits, not from the planner.
    for (leg, gap) in [
        ("lift", raised[2] - 0.010 - 0.030),
        ("approach", above[1] + 0.010 - 0.040),
    ] {
        close(gap, 0.010);
        close(mount["clearanceMm"][leg].as_f64().unwrap() / 1000., gap);
    }
    assert_eq!(s.scene(), rest);
    assert_eq!(s.revision, revision);
}

#[test]
fn rejects_wrong_mount_target_direction_height_and_ridge_fixture() {
    let mut s = Session::default();
    s.load(serde_json::from_value(touching("lid")).unwrap())
        .unwrap();
    for mount in [
        json!({"part":"base","heightMm":1400}),
        json!({"part":"absent","heightMm":1400}),
        json!({"part":"lid","heightMm":0}),
        json!({"part":"lid","heightMm":5001}),
        json!({"part":"lid","heightMm":8}), // Floor cuts the base.
        json!({"part":"lid","heightMm":1400,"ridge":true}),
    ] {
        let args = json!({"directions":{"lid":["+y"]},"mount":mount});
        assert!(run(&mut s, "plan_disassembly", args).is_err(), "{mount}");
    }
    let mut args = json!({"directions":{"lid":["+x"]}});
    let lateral = run(&mut s, "plan_disassembly", args.clone()).unwrap();
    assert_eq!(lateral["steps"][0]["direction"], "+x");
    args["mount"] = json!({"part":"lid","heightMm":1400});
    assert!(run(&mut s, "plan_disassembly", args).is_err());
}

#[test]
fn blocked_path_returns_diagnostics_without_a_mount() {
    let args = json!({"scene":touching("lid"),"directions":{"lid":["-y"]},
        "mount":{"part":"lid","heightMm":1400}});
    let result = run(&mut Session::default(), "exploded_view", args).unwrap();
    blocked(&result, "lid");
    assert!(result.get("mount").is_none());
}

#[test]
fn cli_embeds_the_transfer_but_keeps_geometry_and_motion_identical() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("scene.json"), touching("module").to_string()).unwrap();
    let mut rules = json!({"directions":{"module":["+y"]}});
    for dest in ["plain", "staged"] {
        if dest == "staged" {
            rules["mount"] = json!({"part":"module","heightMm":1200});
        }
        fs::write(root.join("rules.json"), rules.to_string()).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_feta"))
            .current_dir(root)
            .args([
                "disassemble",
                "scene.json",
                "--plan",
                "rules.json",
                "-o",
                dest,
            ])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    let read = |dir: &str, file: &str| fs::read(root.join(dir).join(file)).unwrap();
    for file in [
        "source.json",
        "motion.json",
        "exploded.json",
        "exploded.glb",
        "animated.glb",
    ] {
        assert!(read("plain", file) == read("staged", file), "{file}");
    }
    let report: Value = serde_json::from_slice(&read("staged", "report.json")).unwrap();
    let html = String::from_utf8(read("staged", "viewer.html")).unwrap();
    let (_, payload) = html.split_once("type=\"application/json\">").unwrap();
    let viewer: Value = serde_json::from_str(payload.split_once("</script>").unwrap().0).unwrap();
    assert_eq!(viewer["mount"]["part"], "module");
    assert_eq!(viewer["mount"], report["mount"]);
    assert_eq!(viewer["parts"].as_array().unwrap().len(), 2);
}

#[test]
fn agents_can_find_the_wall_mount_rules() {
    let mut s = Session::default();
    let query = json!({"query":"wall mount","limit":2});
    let result = run(&mut s, "discover_tools", query).unwrap();
    for name in ["plan_disassembly", "exploded_view"] {
        assert!(result["ranked"].as_array().unwrap().contains(&json!(name)));
        let hit = run(&mut s, "discover_tools", json!({"name":name})).unwrap();
        let schema = &hit["tool"]["inputSchema"]["properties"]["mount"];
        assert_eq!(schema["required"], json!(["part", "heightMm"]));
        assert_eq!(schema["properties"]["ridge"]["default"], false);
    }
}
