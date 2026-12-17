#[path = "wiring/connections.rs"]
mod connections;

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
