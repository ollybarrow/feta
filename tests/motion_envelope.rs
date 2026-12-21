//! Verify the reserved space against independent points along the motion.
use feta::inspect::part_bounds;
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

type V = [f64; 3];
type Block = [V; 2];

fn run(dir: &Path, args: &str, ok: bool) {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .env("FETA_UPDATE_CHECK", "0")
        .current_dir(dir)
        .args(args.split_ascii_whitespace())
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args}: {out:?}");
}

fn read(dir: &Path, name: &str) -> Value {
    serde_json::from_slice(&fs::read(dir.join(name)).unwrap()).unwrap()
}

fn vector(value: &Value) -> V {
    serde_json::from_value(value.clone()).unwrap()
}

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let block = |name: &str, x: i32| {
        json!({"name":name,"shape":{
            "type":"box","center":[x,0,-100],"size":[100,40,40]
        }})
    };
    let scene = json!({"version":1,"unit":"mm","name":"Arm","parts":[
        block("Tip",600),block("Hub",100),block("Stand",-1200)
    ]});
    let plan = json!({"name":"Sweep","duration":1,"fps":1,"joints":[
        {"id":"reach","kind":"slider","axis":[1,0,0],"parts":["Ti*"],
         "parent":"swing","keys":[[0,0],[1,0.25]],"ease":"smooth"},
        {"id":"swing","kind":"hinge","axis":[0,1,0],"parts":["Hub"],
         "pivot":[0.1,0,-0.1],"keys":[[0,-75],[1,75]]}
    ]});
    fs::write(tmp.path().join("arm.json"), scene.to_string()).unwrap();
    fs::write(tmp.path().join("move.json"), plan.to_string()).unwrap();
    tmp
}

fn verify_blocks(dir: &Path, report: &Value) -> Vec<Block> {
    let scene = read(dir, "out/scene.json");
    let parts = scene["parts"].as_array().unwrap();
    let meshes = part_bounds(&dir.join("out/model.glb")).unwrap();
    assert_eq!(meshes.len(), parts.len());
    assert_eq!(report["boxes"], parts.len());
    let mut blocks = Vec::<Block>::new();
    let mut volume = 0.;
    for part in parts {
        let mesh = meshes.iter().find(|m| part["name"] == m.name).unwrap();
        let shape = &part["shape"];
        assert_eq!(shape["type"], "box");
        let center = vector(&shape["center"]);
        let size = vector(&shape["size"]);
        assert!(size.iter().all(|&s| s > 0.));
        volume += size.into_iter().product::<f64>();
        let [lo, hi]: Block = [-0.5, 0.5].map(|s| std::array::from_fn(|i| center[i] + s * size[i]));
        for i in 0..3 {
            assert!((lo[i] - f64::from(mesh.min[i])).abs() < 1e-6);
            assert!((hi[i] - f64::from(mesh.max[i])).abs() < 1e-6);
        }
        for [a, b] in &blocks {
            assert!((0..3).any(|i| hi[i] <= a[i] + 1e-9 || b[i] <= lo[i] + 1e-9));
        }
        blocks.push([lo, hi]);
    }
    let cells = report["cells"].as_u64().unwrap();
    assert!((volume - report["volume"].as_f64().unwrap()).abs() < 1e-9);
    assert!((volume - cells as f64 * 0.02f64.powi(3)).abs() < 1e-9);
    for (side, field) in ["min", "max"].into_iter().enumerate() {
        for (i, extreme) in vector(&report[field]).into_iter().enumerate() {
            let merge = if side == 0 { f64::min } else { f64::max };
            let measured = blocks.iter().map(|b| b[side][i]).reduce(merge).unwrap();
            assert!((measured - extreme).abs() < 1e-9);
        }
    }
    blocks
}

fn contains(blocks: &[Block], p: V) -> bool {
    // Allow for the packed source's vertex precision.
    blocks
        .iter()
        .any(|[lo, hi]| (0..3).all(|i| p[i] >= lo[i] - 2e-5 && p[i] <= hi[i] + 2e-5))
}

#[test]
fn a_sliding_tool_on_a_hinge_covers_the_whole_arc_with_room_to_spare() {
    for source in ["arm.json", "arm.glb"] {
        let tmp = fixture();
        let dir = tmp.path();
        if source == "arm.glb" {
            run(dir, "build arm.json -o arm.glb", true);
        }
        let args = format!(
            "motion-envelope {source} move.json --cell 0.02 --margin 0.05 --part Ti* -o out"
        );
        run(dir, &args, true);
        let report = read(dir, "out/report.json");
        assert_eq!(report["parts"], json!(["Tip"]));
        assert_eq!(report["cell"], 0.02);
        assert_eq!(report["margin"], 0.05);
        let boxes = verify_blocks(dir, &report);
        assert!(boxes.len() > 1);
        assert!(!contains(&boxes, [0.1, 0., -0.1])); // Unselected hub.
        assert!(!contains(&boxes, [0.35, 0., -0.1])); // Inside the global box.

        // At one fps, the two baked endpoint poses are joined by linear
        // translation and a signed arc, even though reach uses smooth easing.
        for tick in 0..=100 {
            let t = f64::from(tick) / 100.;
            let (s, c) = (-75. + 150. * t).to_radians().sin_cos();
            for corner in 0..8 {
                let sign = |bit| if corner & bit == 0 { -1. } else { 1. };
                let r = 0.5 + 0.25 * t + 0.05 * sign(1);
                let z = 0.02 * sign(4);
                let pt = [0.1 + c * r + s * z, 0.02 * sign(2), -0.1 - s * r + c * z];
                for axis in 0..3 {
                    for margin in [-0.05, 0.05] {
                        let mut p = pt;
                        p[axis] += margin;
                        assert!(contains(&boxes, p), "{source}, t={t}, missing {p:?}");
                    }
                }
            }
        }
        let plan = read(dir, "out/motion.json");
        assert_eq!(plan["joints"][0]["parts"], json!(["part:Tip"]));
        let html = fs::read_to_string(dir.join("out/review.html")).unwrap();
        assert!(!html.contains("<script src="));
        let (_, rest) = html
            .split_once(r#"<script id="project" type="application/json">"#)
            .unwrap();
        let data: Value = serde_json::from_str(rest.split_once("</script>").unwrap().0).unwrap();
        assert_eq!(data["plan"], plan);
        assert_eq!(data["report"], report);
        assert_eq!(data["blocks"].as_array().unwrap().len(), boxes.len());
        run(dir, "build out/scene.json --standard -o rebuilt.glb", true);
        run(dir, &args, false);
        assert_eq!(read(dir, "out/report.json"), report);
    }
}

#[test]
fn default_and_explicit_selections_reserve_the_same_space_and_skip_fixed_parts() {
    let tmp = fixture();
    let dir = tmp.path();
    // The greatest extension is authored between frame times.
    let mut plan = read(dir, "move.json");
    plan["joints"][0]["keys"] = json!([[0, 0], [0.25, 1.25], [1, 0]]);
    fs::write(dir.join("move.json"), plan.to_string()).unwrap();
    let base = "motion-envelope arm.json move.json --cell 0.04";
    run(dir, &format!("{base} -o all"), true);
    run(
        dir,
        &format!("{base} --part Tip --part part:Hub -o both"),
        true,
    );
    let report = read(dir, "all/report.json");
    assert_eq!(report["parts"], json!(["Hub", "Tip"]));
    assert!(vector(&report["min"])[0] > -1.);
    assert!(vector(&report["max"])[0] > 1.45);
    assert_eq!(read(dir, "all/scene.json"), read(dir, "both/scene.json"));
}

#[test]
fn invalid_settings_and_selections_leave_no_output() {
    let tmp = fixture();
    let dir = tmp.path();
    for flags in [
        "",
        "--cell 0",
        "--cell NaN",
        "--cell -1",
        "--cell 0.03 --cell 0.04",
        "--cell 1e-100",
        "--cell 0.03 --margin -1",
        "--cell 0.03 --margin inf",
        "--cell 0.03 --part Tip --part Stand",
        "--cell 0.03 --part Missing*",
    ] {
        run(
            dir,
            &format!("motion-envelope arm.json move.json {flags} -o bad"),
            false,
        );
        assert!(!dir.join("bad").exists(), "{flags}");
    }
}
