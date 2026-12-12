#[path = "parallel/mock.rs"]
mod mock;

use serde_json::{json, Value};
use std::{env, fs, path::Path, process::Command};
use tempfile::TempDir;

#[test]
#[ignore = "subprocess entry point for tests/studio/relay.rs"]
fn mock_studio_tool() {
    mock::run();
}

fn read(path: impl AsRef<Path>) -> Value {
    let path = path.as_ref();
    let data = fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_slice(&data).unwrap()
}

fn studio(dir: &Path, codex: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_feta"));
    cmd.current_dir(dir)
        .args(["studio", "A cabinet with two adjacent panels", "-o", "out"])
        .env("FETA_CODEX", codex);
    cmd
}

fn run(mode: &str, count: &str, success: bool) -> TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    let codex = dir.join(format!("codex{}", env::consts::EXE_SUFFIX));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/studio/relay.rs");
    let compiled = Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .arg(source)
        .arg("-o")
        .arg(&codex)
        .status()
        .unwrap();
    assert!(compiled.success());
    let output = studio(&dir, &codex)
        .args(["--parallel", count])
        .env("FETA_TEST_HOME", &dir)
        .env("FETA_TEST_MODE", mode)
        .env("FETA_TEST_DRIVER", env::current_exe().unwrap())
        .output()
        .unwrap();
    if let Ok(error) = fs::read_to_string(dir.join("mock.error")) {
        panic!("{mode}: {error}");
    }
    assert_eq!(
        output.status.success(),
        success,
        "{mode}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        read(dir.join("surveyor-1.json"))["parallel"],
        count.parse::<u64>().unwrap()
    );
    tmp
}

fn worker(dir: &Path, id: &str, attempts: usize, state: &str) {
    let status = read(dir.join(format!("out/components/{id}/status.json")));
    assert_eq!(status["status"], state);
    assert_eq!(status["attempts"], attempts);
    assert!(dir.join(format!("{id}-{attempts}.json")).is_file());
    assert!(!dir.join(format!("{id}-{}.json", attempts + 1)).exists());
}

fn unpublished(dir: &Path) {
    assert_eq!(read(dir.join("out/status.json"))["status"], "failed");
    for path in [
        "out/model.glb",
        "out/preview.png",
        "reviewer-1.json",
        "repair-1.json",
    ] {
        assert!(!dir.join(path).exists(), "{path}");
    }
}

#[test]
fn simultaneous_components_retry_locally_and_merge_in_survey_order() {
    let tmp = run("retry", "2", true);
    let dir = tmp.path();
    worker(dir, "left", 1, "accepted");
    worker(dir, "right", 3, "accepted");
    let error = read(dir.join("right-2.json"))["issues"].to_string();
    assert!(error.contains("normal"), "{error}");
    let error = read(dir.join("right-3.json"))["issues"].to_string();
    assert!(error.contains("invalid embedded PNG"), "{error}");
    let out = dir.join("out");
    assert_eq!(read(out.join("measurements.json")), mock::measurements());
    assert_eq!(read(out.join("team.json")), mock::team());
    let scene = read(out.join("source/scene.json"));
    assert_eq!(scene["name"], "Cabinet");
    let parts = scene["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0]["name"], "panel.right");
    assert_eq!(parts[1]["name"], "panel.left");
    assert!(out.join("source/REBUILD.md").is_file());
    let round = out.join("rounds/01");
    assert_eq!(read(round.join("scene.json")), scene);
    let inspection = read(round.join("views/inspection.json"));
    assert_eq!(inspection["cameras"]["detail"]["width"], 1.25);
    assert_eq!(read(round.join("audit.json"))["pass"], true);
    assert_eq!(read(round.join("review.json"))["accept"], true);
    assert_eq!(read(out.join("status.json"))["round"], 1);
    let model = fs::read(out.join("model.glb")).unwrap();
    assert_eq!(model, fs::read(round.join("model.glb")).unwrap());
    let session = feta::operations::read_scene(&out.join("source/scene.json")).unwrap();
    assert_eq!(model, feta::glb::packed(&session.meshes()).unwrap());
}

#[test]
fn duplicate_name_retries_one_job_then_audit_and_review_repair_the_assembly() {
    let tmp = run("repair", "2", true);
    let dir = tmp.path();
    worker(dir, "left", 2, "accepted");
    worker(dir, "right", 1, "accepted");
    let issues = read(dir.join("left-2.json"))["issues"].to_string();
    assert!(issues.contains("panel.right"), "{issues}");
    let out = dir.join("out");
    let first = out.join("rounds/01");
    let audit = read(first.join("audit.json"));
    assert_eq!(audit["pass"], false);
    assert_eq!(read(dir.join("repair-1.json"))["issues"], audit["issues"]);
    assert!(!first.join("review.json").exists());
    let rejected = read(out.join("rounds/02/review.json"));
    assert_eq!(rejected["accept"], false);
    assert_eq!(
        read(dir.join("repair-2.json"))["issues"],
        rejected["issues"]
    );
    for (i, round) in [(1, "02"), (2, "03")] {
        let folder = out.join("rounds").join(round);
        let board = folder.join("views/board.png").canonicalize().unwrap();
        let review = read(dir.join(format!("reviewer-{i}.json")));
        assert!(review["views"].as_array().unwrap().contains(&json!(board)));
        assert_eq!(read(folder.join("audit.json"))["pass"], true);
    }
    assert_eq!(read(out.join("status.json"))["round"], 3);
    assert_eq!(
        read(out.join("source/scene.json"))["parts"][0]["color"],
        "#008800"
    );
    for (name, approved) in [
        ("model.glb", "model.glb"),
        ("preview.png", "views/hero.png"),
    ] {
        assert_eq!(
            fs::read(out.join(name)).unwrap(),
            fs::read(out.join("rounds/03").join(approved)).unwrap()
        );
    }
}

#[test]
fn exhausted_component_prevents_partial_review_and_publication() {
    let tmp = run("exhaust", "2", false);
    let dir = tmp.path();
    worker(dir, "left", 1, "accepted");
    worker(dir, "right", 3, "failed");
    unpublished(dir);
}

#[test]
fn survey_must_allocate_the_requested_number_of_jobs_before_launch() {
    let tmp = run("mismatch", "4", false);
    let dir = tmp.path();
    let retry = read(dir.join("surveyor-2.json"));
    assert!(!retry["issues"].as_array().unwrap().is_empty());
    assert!(!dir.join("right-1.json").exists());
    assert!(!dir.join("left-1.json").exists());
    unpublished(dir);
}

#[test]
fn invalid_parallel_options_fail_before_reserving_a_project() {
    let tmp = tempfile::tempdir().unwrap();
    let tool = env!("CARGO_BIN_EXE_feta");
    for flags in [
        &["--parallel"][..],
        &["--parallel", "one"],
        &["--parallel", "1"],
        &["--parallel", "5"],
        &["--parallel", "2", "--parallel", "3"],
        &["--parallel", "2", "--blender", tool],
        &["--blender", tool, "--parallel", "2"],
    ] {
        let output = studio(tmp.path(), Path::new(tool))
            .args(flags)
            .output()
            .unwrap();
        assert!(!output.status.success(), "{flags:?}");
        assert!(!tmp.path().join("out").exists(), "{flags:?}");
    }
}
