use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

const MODEL: &str = "scene.json";
const PLAN: &str = "guide.json";
const CSV: &str = "parts.csv";
const TEXT: &str = "steps.md";
const GENERATE: &[&str] = &[MODEL, PLAN, "-o", "guide"];
const CHECK: &[&str] = &["check", MODEL, PLAN, "-o", "guide"];

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for file in [MODEL, PLAN, CSV, TEXT] {
        fs::copy(
            Path::new("examples/guide").join(file),
            dir.path().join(file),
        )
        .unwrap();
    }
    dir
}

fn run(dir: &Path, args: &[&str], ok: bool) -> Value {
    let result = Command::new(env!("CARGO_BIN_EXE_feta"))
        .arg("guide")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert_eq!(result.status.success(), ok, "{args:?} {result:?}");
    serde_json::from_slice(if ok { &result.stdout } else { &result.stderr }).unwrap()
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn illustrated_guide_and_stale_inputs() {
    let d = fixture();
    let root = d.path();
    assert_eq!(run(root, GENERATE, true)["items"], 8);
    let out = root.join("guide");
    let manifest = read(&out.join("manifest.json"));
    assert_eq!(manifest["parts"][6]["id"], "G");
    assert_eq!(manifest["parts"][6]["steps"], json!([3]));
    assert_eq!(manifest["outputs"].as_object().unwrap().len(), 7);
    assert!(fs::read(out.join("guide.pdf"))
        .unwrap()
        .starts_with(b"%PDF-"));
    let html = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(html.contains("instructions.txt"));
    for n in 1..=3 {
        assert!(html.contains(&format!("step-{n:02}.png")));
        for p in manifest["steps"][n - 1]["panels"].as_array().unwrap() {
            assert!(html.contains(p["caption"].as_str().unwrap()));
        }
    }
    assert_eq!(run(root, CHECK, true)["pass"], true);
    run(root, GENERATE, false);
    let parts = fs::read_to_string(root.join(CSV)).unwrap();
    let text = fs::read_to_string(root.join(TEXT)).unwrap();
    fs::write(
        root.join(TEXT),
        format!("Outside the selected section\n{text}"),
    )
    .unwrap();
    run(root, CHECK, true);
    for (file, replacement, expected) in [
        (MODEL, vec![1], "model"),
        ("guide/step-03.png", vec![1], "step-03.png"),
        (
            TEXT,
            text.replace("flat", "sloping").into_bytes(),
            "Compare the pictures",
        ),
        (
            CSV,
            parts.replace("Cap,1", "Cap,2").into_bytes(),
            "quantity",
        ),
        (CSV, parts.replace("68 mm", "70 mm").into_bytes(), "parts"),
        (
            CSV,
            format!("{parts}New,1,,part,new\n").into_bytes(),
            "parts",
        ),
        (
            CSV,
            parts
                .lines()
                .take(8)
                .collect::<Vec<_>>()
                .join("\n")
                .into_bytes(),
            "parts",
        ),
    ] {
        let path = root.join(file);
        let old = fs::read(&path).unwrap();
        fs::write(&path, replacement).unwrap();
        let error = run(root, CHECK, false);
        assert!(
            error["error"]["message"]
                .as_str()
                .unwrap()
                .contains(expected),
            "{error}"
        );
        fs::write(path, old).unwrap();
    }
    run(root, CHECK, true);
}

#[test]
fn invalid_panels_publish_nothing() {
    let d = fixture();
    let root = d.path();
    let plan = read(&root.join(PLAN));
    for (key, value, expected) in [
        (
            "caption",
            json!("one two three four five six seven eight nine ten eleven"),
            "10 words",
        ),
        ("caption", json!("i".repeat(250)), "2 lines"),
        ("install", json!(["base", "base"]), "already installed"),
        ("install", json!(["missing"]), "missing"),
        ("focus", json!(["cap"]), "already installed"),
        ("view", json!([0, 0, 0]), "view direction"),
    ] {
        let mut bad = plan.clone();
        bad["steps"][0]["panels"][0][key] = value;
        fs::write(root.join(PLAN), bad.to_string()).unwrap();
        let error = run(root, &[MODEL, PLAN, "--step", "1", "-o", "guide"], false);
        assert!(
            error["error"]["message"]
                .as_str()
                .unwrap()
                .contains(expected),
            "{error}"
        );
        assert_eq!(fs::read_dir(root).unwrap().count(), 4);
    }
}

#[test]
fn packed_draft_uses_the_same_installed_context_on_continuations() {
    let d = fixture();
    let root = d.path();
    let session = feta::operations::read_scene(&root.join(MODEL)).unwrap();
    let bytes = feta::glb::packed(&session.meshes()).unwrap();
    fs::write(root.join("light.glb"), bytes).unwrap();
    let mut plan = read(&root.join(PLAN));
    let step = &mut plan["steps"][1];
    step["tools"] = json!(["Cloth"]);
    step["warning"] = json!("Keep the spindle upright.");
    for p in step["panels"].as_array_mut().unwrap() {
        p["wide"] = json!(true);
    }
    fs::write(root.join(PLAN), plan.to_string()).unwrap();
    let csv = fs::read_to_string(root.join(CSV)).unwrap();
    fs::write(
        root.join(CSV),
        format!("{csv}Cloth,1,\"Clean, dry\",tool,\n"),
    )
    .unwrap();
    let result = run(
        root,
        &["light.glb", PLAN, "--step", "2", "-o", "draft"],
        true,
    );
    assert_eq!(result["files"], json!(["step-02.png", "step-02-2.png"]));
    let data = fs::read(root.join("draft/step-02-2.png")).unwrap();
    let mut png = png::Decoder::new(data.as_slice()).read_info().unwrap();
    let mut pixels = vec![0; png.output_buffer_size()];
    png.next_frame(&mut pixels).unwrap();
    let count = |color| {
        pixels
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|&&p| p == color)
            .count()
    };
    // Previously installed surfaces still surround the blue balcony.
    assert!(count([224, 228, 231]) > 1000);
    assert!(count([85, 118, 145]) > 1000);
    assert!(!root.join("draft/guide.pdf").exists());
}
