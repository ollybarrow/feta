use super::read;
use feta::{engineering, operations, session::Session, wiring};
use serde_json::json;
use std::{fs, path::Path};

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
