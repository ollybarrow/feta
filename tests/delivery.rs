use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn run(root: &Path, args: &[&str], ok: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_feta"))
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert_eq!(output.status.success(), ok, "{args:?} {output:?}");
    serde_json::from_slice(if ok { &output.stdout } else { &output.stderr }).unwrap()
}

#[test]
fn a_batch_matches_individual_builds_and_preserves_existing_directories() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("cart.json"),
        include_str!("../examples/cart.json"),
    )
    .unwrap();
    let formats = "json,glb,step,stl,obj,3mf,iges,ply,fbx,usdz,dxf,svg,pdf";
    let args = ["batch", "cart.json", "--formats", formats, "-o", "assets"];
    let report = run(root, &args, true);
    assert_eq!(report["files"].as_array().unwrap().len(), 13);
    for ext in formats.split(',') {
        let file = format!("model.{ext}");
        run(root, &["build", "cart.json", "-o", &file], true);
        assert_eq!(
            fs::read(root.join("assets").join(&file)).unwrap(),
            fs::read(root.join(&file)).unwrap(),
            "{file}"
        );
    }
    run(root, &args, false);
    assert_eq!(fs::read_dir(root.join("assets")).unwrap().count(), 14);
}

#[test]
fn bad_plans_fail_before_launching_the_optional_kernel() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("scene.json"),
        include_str!("../examples/cad/plate.json"),
    )
    .unwrap();
    for op in [
        json!({"op":"fillet","target":"plate","radius_mm":-1}),
        json!({"op":"hollow","target":"plate","thickness_mm":1,"opening":"left"}),
        json!({"op":"union","target":"plate","tool":"boss","unknown":1}),
    ] {
        fs::write(
            root.join("plan.json"),
            json!({"operations":[op]}).to_string(),
        )
        .unwrap();
        let error = run(
            root,
            &[
                "cad",
                "build",
                "scene.json",
                "--plan",
                "plan.json",
                "-o",
                "part.stp",
            ],
            false,
        );
        assert_eq!(error["ok"], false);
        assert!(!root.join("part.stp").exists());
    }
}

#[test]
#[ignore = "requires the optional Open CASCADE Python environment"]
fn precision_model_with_fillet_and_booleans_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("plate.json"),
        include_str!("../examples/cad/plate.json"),
    )
    .unwrap();
    fs::write(
        root.join("ops.json"),
        include_str!("../examples/cad/plate-ops.json"),
    )
    .unwrap();
    let args = [
        "cad",
        "build",
        "plate.json",
        "--plan",
        "ops.json",
        "-o",
        "result.stp",
    ];
    let report = run(root, &args, true);
    assert_eq!(report["parts"][0]["solids"], 1);
    assert_eq!(report["parts"][0]["name"], "plate");
    let text = fs::read_to_string(root.join("result.stp")).unwrap();
    assert!(text.contains("CYLINDRICAL_SURFACE") && text.contains("ADVANCED_FACE"));
    run(root, &args, false);
    let imported = run(
        root,
        &["cad", "import", "result.stp", "-o", "scene.json"],
        true,
    );
    assert_eq!(imported["parts"], 1);
    let scene = run(root, &["inspect", "scene.json"], true);
    assert_eq!(scene["meshes"][0]["name"], "plate");
    for (k, expected) in [0.08, 0.02, 0.048].iter().enumerate() {
        let mesh = &scene["meshes"][0];
        let actual = mesh["max"][k].as_f64().unwrap() - mesh["min"][k].as_f64().unwrap();
        assert!((actual - expected).abs() < 1e-6);
    }
}
