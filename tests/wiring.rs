use feta::{operations, session::Session};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn cli(dir: &Path, args: &[&str], ok: bool) -> Value {
    let p = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .arg("wiring")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        p.status.success(),
        ok,
        "{args:?} {}",
        String::from_utf8_lossy(&p.stderr)
    );
    serde_json::from_slice(if ok { &p.stdout } else { &p.stderr }).unwrap()
}

fn lead() -> Value {
    serde_json::from_str(include_str!("../examples/wiring/lead.json")).unwrap()
}

fn file(root: &Path, name: &str, data: &Value) {
    fs::write(root.join(name), serde_json::to_vec(data).unwrap()).unwrap();
}

fn inspect(plan: Value) -> Result<Value, operations::Fault> {
    feta::wiring::run(&Session::default(), plan, None, false)
}

#[test]
fn lead_resolves_opposed_pin_orders_and_preserves_exact_lengths() {
    let data = inspect(lead()).unwrap();
    assert_eq!(data["pass"], true);
    assert_eq!(data["total_cut_mm"], 159.);
    assert_eq!(data["total_route_mm"], 140.);
    let first = &data["wires"][0];
    assert_eq!(
        first["points_mm"],
        json!([[-35., 0., 1.27], [35., 0., 1.27]])
    );
    assert_eq!(first["net"], "Signal");
    assert_eq!(data["connectors"][1]["pins"][1]["wire"], "W1");
}

#[test]
fn builds_editable_harness_and_replays_it_without_overwriting() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("kit.json"),
        include_bytes!("../examples/wiring/sensor-harness.json"),
    )
    .unwrap();
    let report = cli(d, &["check", "kit.json"], true);
    assert_eq!(report["pass"], true, "{}", report["warnings"]);
    assert_eq!(report["ties"].as_array().unwrap().len(), 4);
    assert_eq!(fs::read_dir(d).unwrap().count(), 1);
    let args = ["build", "kit.json", "-o", "kit"];
    let build = cli(d, &args, true);
    assert_eq!(build["wires"], 8);
    let folder = d.join("kit");
    for name in [
        "preview.png",
        "scene.json",
        "model.glb",
        "wiring.html",
        "wiring.svg",
        "plan.json",
        "cut-list.csv",
        "bom.csv",
        "pinout.csv",
        "report.json",
    ] {
        assert!(folder.join(name).is_file(), "{name}");
    }
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(folder.join("report.json")).unwrap()).unwrap(),
        report
    );
    assert_eq!(
        fs::read_to_string(folder.join("cut-list.csv"))
            .unwrap()
            .lines()
            .count(),
        9
    );
    assert_eq!(
        fs::read_to_string(folder.join("pinout.csv"))
            .unwrap()
            .lines()
            .count(),
        17
    );
    let stored = fs::read(folder.join("scene.json")).unwrap();
    let inline = feta::wiring::run(
        &Session::default(),
        serde_json::from_slice(include_bytes!("../examples/wiring/sensor-harness.json")).unwrap(),
        None,
        true,
    )
    .unwrap();
    assert_eq!(
        inline["scene"],
        serde_json::from_slice::<Value>(&stored).unwrap()
    );
    let loaded = operations::read_scene(&folder.join("scene.json")).unwrap();
    assert_eq!(
        loaded.inspect(Some("W01")).unwrap()["source"]["shape"]["type"],
        "loft"
    );
    assert_eq!(
        fs::read(folder.join("model.glb")).unwrap(),
        feta::glb::packed(&loaded.meshes()).unwrap()
    );
    let replay = cli(d, &["check", "kit/plan.json"], true);
    assert_eq!(replay, report);
    cli(d, &args, false);
}

#[test]
fn missing_and_duplicate_pins_and_bad_dimensions_fail_before_publication() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    for (path, value) in [
        ("/wires/0/to", json!("J2.X")),
        ("/wires/0/to", json!("J1.1")),
        ("/wires/0/from", json!("J1.2")),
        ("/connectors/0/pins", json!(["1", "1"])),
        ("/connectors/0/exit", json!([0, 0, 0])),
        ("/connectors/0/kind", json!("fake")),
        ("/wires/0/color", json!("#red")),
        ("/wires/1/diameter_mm", json!(0.15)),
        ("/wires/1/awg", json!(48)),
        ("/wires/1/name", json!("W1")),
        ("/connectors/1/name", json!("J1")),
        ("/version", json!(2)),
    ] {
        let mut bad = lead();
        *bad.pointer_mut(path).unwrap() = value;
        file(d, "bad.json", &bad);
        cli(d, &["bad.json", "-o", "bad"], false);
        assert!(!d.join("bad").exists());
    }
    fs::write(d.join("bad.json"), br#"{"name":"a","name":"b"}"#).unwrap();
    cli(d, &["check", "bad.json"], false);
}

#[test]
fn splice_joins_continuity_but_wire_crossings_do_not() {
    let mut plan = json!({"version":1,"name":"junction","connectors":[
        {"name":"S","kind":"splice","pins":3,"at_mm":[0,0,0],"exit":[1,0,0]},
        {"name":"J","kind":"anchor","pins":3,"pitch_mm":5.08,"at_mm":[50,0,0],"exit":[-1,0,0]}],
        "wires":[{"name":"A","from":"S.1","to":"J.3","net":"Sense"},
        {"name":"B","from":"S.2","to":"J.2"}]});
    let report = inspect(plan.clone()).unwrap();
    assert_eq!(report["nets"].as_array().unwrap().len(), 1);
    assert_eq!(report["wires"][1]["net"], "Sense");
    assert_eq!(report["connectors"][0]["pins"][2]["net"], "Sense");
    assert!(report["connectors"][1]["pins"][0]["net"].is_null());
    plan["wires"][1]["net"] = json!("Other");
    assert!(inspect(plan)
        .unwrap_err()
        .message
        .contains("conflicting nets"));
    let mut cross = lead();
    cross["wires"][0]["to"] = json!("J2.1");
    cross["wires"][1]["to"] = json!("J2.2");
    let report = inspect(cross).unwrap();
    assert_eq!(report["pass"], false);
    assert!(report["warnings"].to_string().contains("overlap"));
    assert_eq!(report["nets"].as_array().unwrap().len(), 2);
}

#[test]
fn pin_expectations_detect_conflicts_and_disconnected_nets() {
    let mut p = lead();
    p["connectors"][0]["pin_nets"] = json!({"1":"Return"});
    assert!(inspect(p).unwrap_err().message.contains("conflicting nets"));
    let mut p = lead();
    p["wires"][1]["net"] = json!("Signal");
    assert!(inspect(p).unwrap()["warnings"]
        .to_string()
        .contains("disconnected"));
    let mut p = lead();
    p["wires"].as_array_mut().unwrap().pop();
    p["connectors"][0]["pin_nets"] = json!({"2":"Return"});
    assert!(inspect(p).unwrap()["warnings"]
        .to_string()
        .contains("has no wire"));
}

#[test]
fn mounting_follows_host_without_mutating_session() {
    let mut session = Session::default();
    let part = json!({"name":"base","color":"#114578","shape":{"type":"box","center":[-0.04,0,0],"size":[0.01,0.02,0.03]}});
    operations::run(&mut session, "put", json!({"part":part})).unwrap();
    let mut p = lead();
    p["connectors"][0]["part"] = json!("base");
    p["connectors"][0]["at_mm"] = json!([5, 0, 0]);
    let err =
        operations::run(&mut session, "wiring", json!({"plan":p,"ifRevision":0})).unwrap_err();
    assert_eq!(err.code, "revision_conflict");
    let result = operations::run(&mut session, "wiring", json!({"plan":p,"ifRevision":1})).unwrap();
    assert!((result["total_route_mm"].as_f64().unwrap() - 140.).abs() < 0.001);
    assert_eq!(result["scene"]["parts"][0]["name"], "base");
    assert_eq!(session.revision, 1);
    assert_eq!(session.meshes().len(), 1);
    p["wires"][1]["name"] = json!("base");
    let err = operations::run(&mut session, "wiring", json!({"plan":p})).unwrap_err();
    assert!(err.message.contains("replace"));
}

#[test]
fn safely_formats_hostile_names_in_portable_files() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let mut p = lead();
    p["name"] = json!("</script><script>alert(1)</script>");
    p["wires"][0]["net"] = json!("=sum(1,2)");
    file(d, "plan.json", &p);
    cli(d, &["plan.json", "-o", "test"], true);
    for name in ["test/wiring.html", "test/wiring.svg"] {
        let file = fs::read_to_string(d.join(name)).unwrap();
        assert!(!file.contains("<script>alert(1)"));
        assert!(!file.contains("<!--DATA-->"));
    }
    assert!(fs::read_to_string(d.join("test/cut-list.csv"))
        .unwrap()
        .contains("\"'=sum(1,2)\""));
}
