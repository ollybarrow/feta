use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

fn run(dir: &Path, output: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .env("PATH", dir.join("no-worker-programs"))
        .args(["assemble", ".", "-o", output])
        .output()
        .unwrap()
}

fn put(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}

fn job(dir: &Path, id: &str, count: usize, offset: usize) {
    let parts: Vec<_> = (0..count)
        .map(|i| {
            json!({"name":format!("box-{i}"), "shape":{
                "type":"box", "center":[(i+offset)%32,0,(i+offset)/32], "size":[0.8,0.8,0.8]
            }})
        })
        .collect();
    put(
        &dir.join(format!("jobs/{id}.json")),
        &json!({"version":1,"name":id,"parts":parts}),
    );
}

fn project(first_job_parts: usize) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("jobs")).unwrap();
    put(
        &dir.path().join("plan.json"),
        &json!({
            "name":"Assembly","frame":"Part centres in metres, Y up","jobs":[
                {"id":"z-first","brief":"Create the frame"},{"id":"a-last","brief":"Create the cap"}
            ]
        }),
    );
    job(dir.path(), "z-first", first_job_parts, 0);
    job(dir.path(), "a-last", 1, first_job_parts);
    dir
}

#[test]
fn assembles_513_parts_in_plan_order_to_glb_and_png_offline() {
    let tmp = project(512);
    let dir = tmp.path();
    for name in ["assembly.glb", "preview.png"] {
        let result = run(dir, name);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let report: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(report["parts"], 513);
        assert_eq!(report["jobs"], 2);
        assert_eq!(report["bytes"], fs::metadata(dir.join(name)).unwrap().len());
    }
    let glb = fs::read(dir.join("assembly.glb")).unwrap();
    assert_eq!(&glb[..4], b"glTF");
    let length = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let document: Value = serde_json::from_slice(&glb[20..20 + length]).unwrap();
    let nodes = document["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 513);
    assert_eq!(nodes[0]["name"], "z-first/box-0");
    assert_eq!(nodes[511]["name"], "z-first/box-511");
    assert_eq!(nodes[512]["name"], "a-last/box-0");
    let mut png = png::Decoder::new(fs::File::open(dir.join("preview.png")).unwrap())
        .read_info()
        .unwrap();
    let mut pixels = vec![0; png.output_buffer_size()];
    let image = png.next_frame(&mut pixels).unwrap();
    assert_eq!((image.width, image.height), (384, 384));
    assert!(!dir.join("scene.json").exists());
}

#[test]
fn assembles_geometry_exports_and_protects_history() {
    let tmp = project(1);
    let dir = tmp.path();
    for file in ["team.step", "team.stp", "team.obj", "team.stl"] {
        let result = run(dir, file);
        assert!(result.status.success(), "{result:?}");
        let report: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(report["parts"], 2);
        assert_eq!(report["triangles"], 24);
        assert_eq!(report["bytes"], fs::metadata(dir.join(file)).unwrap().len());
    }
    let read = |file: &str| fs::read(dir.join(file)).unwrap();
    assert_eq!(read("team.step"), read("team.stp"));
    assert_eq!(read("team.stl").len(), 84 + 24 * 50);
    for file in ["team.step", "team.obj"] {
        let text = String::from_utf8(read(file)).unwrap();
        assert!(text.find("z-first/box-0").unwrap() < text.find("a-last/box-0").unwrap());
    }
    fs::create_dir(dir.join("events")).unwrap();
    fs::create_dir(dir.join("objects")).unwrap();
    fs::write(dir.join("events/v1-1.json"), "{}").unwrap();
    assert!(!run(dir, "objects/team.step").status.success());
    assert!(!dir.join("objects/team.step").exists());
}

#[test]
fn failed_reassembly_preserves_the_previous_export_and_the_project_sources() {
    let tmp = project(1);
    let dir = tmp.path();
    assert!(run(dir, "result.glb").status.success());
    let output = fs::read(dir.join("result.glb")).unwrap();
    let plan = fs::read(dir.join("plan.json")).unwrap();
    assert!(!run(dir, "plan.json").status.success());
    assert_eq!(fs::read(dir.join("plan.json")).unwrap(), plan);
    let component = dir.join("jobs/a-last.json");
    let original = fs::read(&component).unwrap();
    assert!(!run(dir, "jobs/a-last.json").status.success());
    assert_eq!(fs::read(&component).unwrap(), original);
    fs::write(&component, br#"{"version":1,"name":"empty","parts":[]}"#).unwrap();
    let failed = run(dir, "result.glb");
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("component a-last has no parts"));
    assert_eq!(fs::read(dir.join("result.glb")).unwrap(), output);
}

#[cfg(unix)]
#[test]
fn large_team_package_rebuilds_from_its_saved_component_scenes() {
    let tmp = project(512);
    let dir = tmp.path();
    let worker = r#"
        IFS= read -r task
        case "$task" in
          *'"role":"planner"'*) cat plan.json ;;
          *'"job":{"brief":"Create the frame"'*) cat jobs/z-first.json ;;
          *'"job":{"brief":"Create the cap"'*) cat jobs/a-last.json ;;
          *) exit 1 ;;
        esac"#;
    let result = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .args([
            "team",
            "Create the fixture",
            "-o",
            "package",
            "--",
            "/bin/sh",
            "-c",
            worker,
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(report["scene"].is_null());
    let project = dir.join("package");
    assert!(!project.join("scene.json").exists());
    for (from, to) in [("model.glb", "rebuilt.glb"), ("preview.png", "rebuilt.png")] {
        let rebuilt = run(&project, to);
        assert!(
            rebuilt.status.success(),
            "{}",
            String::from_utf8_lossy(&rebuilt.stderr)
        );
        assert_eq!(
            fs::read(project.join(from)).unwrap(),
            fs::read(project.join(to)).unwrap()
        );
    }
}
