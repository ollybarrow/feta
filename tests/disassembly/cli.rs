use super::{close, touching};
use feta::{animation, inspect::part_bounds};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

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
fn visualize_embeds_editable_open_surfaces_without_claiming_a_path() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let source = json!({
        "version":1,"name":"Open panel","unit":"mm",
        "parts":[{"name":"skin</script><b>","color":"#123456",
            "shape":{"type":"mesh","positions":[[0,0,0],[125,0,0],[0,125,0]],"indices":[0,1,2]}}]
    });
    fs::write(root.join("skin.json"), source.to_string()).unwrap();
    let invoke = |dest| {
        Command::new(env!("CARGO_BIN_EXE_feta"))
            .current_dir(root)
            .args(["visualize", "skin.json", "-o", dest])
            .output()
            .unwrap()
    };
    assert!(!invoke("view.json").status.success());
    let result = invoke("view.html");
    assert!(result.status.success(), "{result:?}");
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["triangles"], 1);
    let path = root.join("view.html");
    let html = fs::read_to_string(&path).unwrap();
    assert!(!html.contains("skin</script>"));
    let (_, payload) = html.split_once("type=\"application/json\">").unwrap();
    let scene: Value = serde_json::from_str(payload.split_once("</script>").unwrap().0).unwrap();
    assert_eq!(scene["source"]["parts"][0]["name"], "skin</script><b>");
    assert_eq!(
        scene["source"]["parts"][0]["shape"]["positions"][1][0],
        0.125
    );
    assert_eq!(scene["steps"], json!([]));
    assert!(scene["pass"].is_null());
    fs::write(&path, "keep me").unwrap();
    assert!(!invoke("view.html").status.success());
    assert_eq!(fs::read_to_string(path).unwrap(), "keep me");
}
