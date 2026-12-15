//! Cross-command tests exercise the saved files as a user would reopen them.
use feta::{engineering, operations, session::Session, wiring};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn read(p: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}
fn cli(dir: &Path, args: &[&str], ok: bool) -> Value {
    let result = Command::new(env!("CARGO_BIN_EXE_feta"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert_eq!(
        result.status.success(),
        ok,
        "{args:?} {}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(if ok { &result.stdout } else { &result.stderr }).unwrap()
}

#[test]
fn mount_check_and_wire_a_two_layer_board() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    for file in ["base", "board", "assembly", "tolerance", "wiring"] {
        let path = format!("{file}.json");
        fs::copy(format!("examples/electronics/{path}"), d.join(path)).unwrap();
    }
    let args = [
        "electronics",
        "build",
        "board.json",
        "--scene",
        "base.json",
        "-o",
        "pcb",
    ];
    let board = cli(d, &args, true);
    assert_eq!(board["pass"], true);
    for f in [
        "board.html",
        "schematic.svg",
        "bom.csv",
        "groups.json",
        "ports.json",
        "board.kicad_pcb",
        "netlist.json",
    ] {
        assert!(d.join("pcb").join(f).is_file());
    }
    let pcb = read(d.join("pcb/report.json"));
    assert_eq!(pcb["nets"].as_array().unwrap().len(), 3);
    assert_eq!(pcb["groups"], read(d.join("assembly.json"))["groups"]);
    let pin = &pcb["ports"][0];
    assert_eq!(pin["pin_nets"]["2"], "GND");
    let reimport = cli(d, &["electronics", "check", "pcb/board.kicad_pcb"], true);
    assert_eq!(reimport["nets"], pcb["nets"]);
    assert_eq!(reimport["ports"], pcb["ports"]);
    assert_eq!(reimport["pass"], true);
    let topology = cli(d, &["manufacture", "pcb/scene.json"], true);
    for p in topology["parts"].as_array().unwrap() {
        assert_eq!(p["boundary_edges"], 0, "{}", p["name"]);
        assert_eq!(p["duplicate_faces"], 0, "{}", p["name"]);
        assert_eq!(p["non_manifold_edges"], 0, "{}", p["name"]);
        assert_eq!(p["orientation_ok"], true, "{}", p["name"]);
    }
    cli(d, &args, false);
    assert_eq!(pcb, read(d.join("pcb/report.json")));
    for args in [
        &[
            "assembly",
            "pcb/scene.json",
            "assembly.json",
            "-o",
            "mounted",
        ][..],
        &[
            "tolerance",
            "mounted/scene.json",
            "tolerance.json",
            "-o",
            "fit",
        ],
        &[
            "wiring",
            "wiring.json",
            "--scene",
            "fit/scene.json",
            "-o",
            "done",
        ],
    ] {
        let result = cli(d, args, true);
        assert_eq!(result["pass"], true, "{result}");
        let folder = d.join(args.last().unwrap());
        for file in [
            "model.glb",
            "preview.png",
            "source.json",
            "plan.json",
            "scene.json",
            "report.json",
        ] {
            assert!(folder.join(file).is_file());
        }
    }
    assert!(d.join("mounted/exploded.glb").is_file());
    assert!(fs::read_to_string(d.join("mounted/instructions.md"))
        .unwrap()
        .contains("PCB"));
    let a = read(d.join("mounted/report.json"));
    assert!(a["max_residual_mm"].as_f64().unwrap() < 0.001);
    let fit = read(d.join("fit/report.json"));
    assert!((fit["stacks"][0]["max_mm"].as_f64().unwrap() - 7.75).abs() < 1e-5);
    assert!(fs::read_to_string(d.join("fit/tolerances.csv"))
        .unwrap()
        .contains("M3 through board"));
    let harness = read(d.join("done/report.json"));
    assert_eq!(harness["wires"][0]["net"], "VCC");
    assert_eq!(harness["wires"][1]["outside_mm"], 1.5);
    for wire in harness["wires"].as_array().unwrap() {
        assert!(!wire["via_mm"].as_array().unwrap().is_empty());
        assert!((wire["points_mm"][0][1].as_f64().unwrap() - 6.15).abs() < 0.001);
    }
    assert!(fs::read_to_string(d.join("done/bom.csv"))
        .unwrap()
        .contains("Return.sleeve"));
    let scene = operations::read_scene(&d.join("done/scene.json")).unwrap();
    assert_eq!(scene.meshes().len(), 35);
}

#[test]
fn operations_are_read_only_and_guarded_by_revision() {
    for (op, source, plan) in [
        ("assembly", "assembly/source", "assembly/mates"),
        ("tolerance", "tolerance/scene", "tolerance/plan"),
        ("electronics", "electronics/base", "electronics/board"),
    ] {
        let mut base =
            operations::read_scene(Path::new(&format!("examples/{source}.json"))).unwrap();
        let before = serde_json::to_value(base.scene()).unwrap();
        let plan = read(format!("examples/{plan}.json"));
        let revision = base.revision;
        let err = operations::run(&mut base, op, json!({"plan":plan,"ifRevision":revision+1}))
            .unwrap_err();
        assert_eq!(err.code, "revision_conflict");
        let response =
            operations::run(&mut base, op, json!({"plan":plan,"ifRevision":revision})).unwrap();
        assert_eq!(response["pass"], true);
        assert_eq!(response["revision"], revision);
        assert!(response["scene"]["parts"].is_array());
        if op == "assembly" {
            assert!(response["exploded"]["parts"].is_array());
        }
        assert_eq!(before, serde_json::to_value(base.scene()).unwrap());
        assert_eq!(base.revision, revision);
    }
}

#[test]
fn automatic_routing_repairs_blocked_runs_and_respects_manual_guides() {
    let base = operations::read_scene(Path::new("examples/wiring/avoid-base.json")).unwrap();
    let mut plan = read("examples/wiring/avoid.json");
    let solved = wiring::run(&base, plan.clone(), None, false).unwrap();
    assert_eq!(solved["pass"], true);
    plan["auto_route"] = json!(false);
    let blocked = wiring::run(&base, plan.clone(), None, false).unwrap();
    assert_eq!(blocked["pass"], false);
    plan["auto_route"] = json!(true);
    plan["wires"][0]["via_mm"] = solved["wires"][0]["via_mm"].clone();
    let replay = wiring::run(&base, plan, None, false).unwrap();
    assert_eq!(replay["pass"], true);
    assert_eq!(replay["wires"][0]["auto_route"], false);
    assert_eq!(
        replay["wires"][0]["points_mm"],
        solved["wires"][0]["points_mm"]
    );
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("tray");
    let tray = wiring::run(
        &Session::default(),
        read("examples/wiring/trays.json"),
        Some(&dir),
        false,
    )
    .unwrap();
    assert_eq!(tray["pass"], true);
    assert!(fs::read_to_string(dir.join("bom.csv"))
        .unwrap()
        .contains("Cable tray"));
    assert_eq!(read(dir.join("report.json"))["trays"][0]["length_mm"], 70.);
}

#[test]
fn open_nets_and_invalid_geometry_are_distinct() {
    let check = |p| engineering::run(&Session::default(), "electronics", p, None, false);
    let mut plan = read("examples/electronics/board.json");
    plan["traces"].as_array_mut().unwrap().remove(3);
    let open = check(plan.clone()).unwrap();
    assert_eq!(open["pass"], false);
    assert!(open["nets"]
        .as_array()
        .unwrap()
        .iter()
        .any(|n| n["name"] == "LED_A" && n["connected"] == false));
    plan["holes"][0]["at_mm"] = json!([0, 0]);
    assert!(check(plan).is_err());
    let mut plan = json!({"version":1,"name":"Custom board","size_mm":[20,10],"components":[
        {"reference":"U1","value":"Sensor","footprint":"Tiny","at_mm":[10,5],"body_mm":[3,2,1],
        "pads":[{"pin":"S","size_mm":[1.5,1.0],"shape":"oval","at_mm":[1,0],"net":"OUT"}]}
    ]});
    assert_eq!(check(plan.clone()).unwrap()["pass"], true);
    plan["components"][0]["pads"][0]["drill_mm"] = json!(1);
    assert!(check(plan).is_err());
}

#[test]
fn duplicate_keys_and_ambiguous_commands_do_not_publish() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("duplicate.json"),
        r#"{"version":1,"version":1,"name":"B","size_mm":[10,10],"components":[]}"#,
    )
    .unwrap();
    cli(d, &["electronics", "duplicate.json", "-o", "bad"], false);
    cli(
        d,
        &["electronics", "check", "duplicate.json", "-o", "bad"],
        false,
    );
    assert!(!d.join("bad").exists());
    let entries = cli(d, &["electronics", "catalog"], true);
    assert_eq!(entries["footprints"].as_array().unwrap().len(), 39);
}

#[test]
fn rotated_drills_survive_native_mesh_precision() {
    for (footprint, angle) in [("Terminal_2", 90), ("Header_1x32", 32), ("DIP_8", 45)] {
        let plan = json!({"version":1,"name":"Rotated","size_mm":[150,150],"components":[
            {"reference":"U1","value":"X","footprint":footprint,"at_mm":[75,75],"rotation_deg":angle}
        ]});
        let checked =
            engineering::run(&Session::default(), "electronics", plan, None, false).unwrap();
        assert_eq!(checked["pass"], true);
    }
}
