//! Cross-command tests exercise the saved files as a user would reopen them.
#[path = "engineering/checks.rs"]
mod checks;

use feta::operations;
use serde_json::Value;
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
