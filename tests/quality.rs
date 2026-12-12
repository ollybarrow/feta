#[path = "quality/advanced.rs"]
mod advanced;
#[path = "quality/mock.rs"]
mod mock;
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use tempfile::TempDir;

#[test]
#[ignore = "subprocess entry point for tests/studio/relay.rs"]
fn mock_studio_tool() {
    mock::run();
}

fn command(dir: &Path, worker: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_feta"));
    cmd.current_dir(dir)
        .args(["studio", "A blue display case", "-o", "out"])
        .env("FETA_CODEX", worker);
    cmd
}

struct Run {
    home: TempDir,
    dir: PathBuf,
    status: Value,
    roles: Vec<String>,
}

fn read(path: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn run(mode: &str, flags: &[&str], success: bool) -> Run {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let tool = root.join(format!("codex{}", env::consts::EXE_SUFFIX));
    let relay = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/studio/relay.rs");
    let compiler = env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    assert!(Command::new(compiler)
        .arg(relay)
        .arg("-o")
        .arg(&tool)
        .status()
        .unwrap()
        .success());
    fs::create_dir(root.join("calls")).unwrap();
    let start = Instant::now();
    let output = command(root, &tool)
        .args(flags)
        .env("FETA_TEST_DRIVER", env::current_exe().unwrap())
        .env("FETA_TEST_HOME", root)
        .env("FETA_TEST_MODE", mode)
        .output()
        .unwrap();
    if mode == "timeout" {
        assert!(start.elapsed() < Duration::from_secs(10));
    }
    if let Ok(error) = fs::read_to_string(root.join("mock.error")) {
        panic!("{error}");
    }
    let dir = root.join("out");
    let status = read(dir.join("status.json"));
    assert_eq!(
        output.status.success(),
        success,
        "{} {status}",
        String::from_utf8_lossy(&output.stderr)
    );
    let roles: Vec<_> = fs::read_dir(root.join("calls"))
        .unwrap()
        .map(|f| fs::read_to_string(f.unwrap().path()).unwrap())
        .collect();
    assert_eq!(status["calls"], roles.len());
    assert!(status["calls"].as_u64() <= status["max_calls"].as_u64());
    assert_eq!(read(dir.join("control.json"))["closed"], true);
    assert_eq!(dir.join("model.glb").exists(), success);
    assert_eq!(dir.join("preview.png").exists(), success);
    Run {
        home,
        dir,
        status,
        roles,
    }
}

#[test]
fn sketch_reviews_the_first_build_and_studio_finishes_it() {
    for (mode, calls) in [("sketch", 3), ("studio", 4)] {
        let r = run("pass", &["--mode", mode], true);
        assert_eq!(r.roles.len(), calls);
        assert!(r.roles.iter().any(|s| s == "reviewer"));
        assert_eq!(r.roles.iter().any(|s| s == "finisher"), mode == "studio");
        assert_eq!(read(r.dir.join("rounds/01/audit.json"))["pass"], true);
    }
}

#[test]
fn independent_projects_overlap_then_compare_real_approved_exports() {
    let r = run("peers", &["--mode", "professional", "--lanes", "2"], true);
    assert_eq!(r.status["winner"], "02");
    assert_eq!(r.roles.iter().filter(|s| *s == "surveyor").count(), 1);
    assert_eq!(r.roles.len(), 8);
    let best = r.dir.join("candidates/02");
    let other = r.dir.join("candidates/01");
    for file in [
        "preview.png",
        "source/scene.json",
        "model.glb",
        "measurements.json",
    ] {
        assert_eq!(
            fs::read(best.join(file)).unwrap(),
            fs::read(r.dir.join(file)).unwrap()
        );
        assert!(other.join(file).is_file());
    }
    assert_ne!(
        read(other.join("source/scene.json")),
        read(best.join("source/scene.json"))
    );
    assert_eq!(
        read(r.dir.join("comparisons/01-02/decision.json"))["selected"],
        "02"
    );
}

#[test]
fn invalid_decision_retains_the_incumbent_even_with_sequential_lanes() {
    let r = run("invalid", &["--mode", "professional", "--lanes", "1"], true);
    assert_eq!(r.status["winner"], "01");
    assert!(r.status["comparisons"][0]["error"].is_string());
    assert_eq!(r.status["candidates"][1]["status"], "accepted");
}

#[test]
fn masterpiece_refines_clones_then_stops_after_two_flat_waves() {
    let r = run("plateau", &["--mode", "masterpiece", "--lanes", "2"], true);
    assert_eq!(r.status["winner"], "02");
    assert_eq!(r.status["stop_reason"], "plateau");
    assert_eq!(r.status["comparisons"].as_array().unwrap().len(), 5);
    assert_eq!(r.roles.len(), 22);
    for id in ["03", "05"] {
        let seed = read(r.home.path().join(format!("seed-{id}.json")));
        assert_eq!(seed, read(r.dir.join("source/scene.json")));
        let changed = read(r.dir.join(format!("candidates/{id}/source/scene.json")));
        assert_ne!(seed, changed);
    }
}

#[test]
fn budgets_keep_a_vetted_winner_and_stop_unapproved_or_hanging_runs() {
    let r = run(
        "pass",
        &["--mode", "masterpiece", "--lanes", "2", "--max-calls", "8"],
        true,
    );
    assert_eq!(r.status["winner"], "02");
    assert_eq!(r.status["stop_reason"], "budget");
    assert_eq!(r.roles.len(), 8);
    for (mode, flag) in [("pass", "--max-calls"), ("timeout", "--max-seconds")] {
        let r = run(mode, &["--mode", "professional", flag, "1"], false);
        assert_eq!(r.status["code"], "budget");
        assert_eq!(r.roles, ["surveyor"]);
    }
}

#[test]
fn reject_invalid_limits_before_reserving_a_project() {
    let home = tempfile::tempdir().unwrap();
    for flags in [
        &["--max-calls", "1"][..],
        &["--mode", "studio", "--lanes", "2"],
        &["--mode", "professional", "--parallel", "4", "--lanes", "3"],
        &["--mode", "masterpiece", "--max-seconds", "0"],
    ] {
        let output = command(home.path(), Path::new(env!("CARGO_BIN_EXE_feta")))
            .args(flags)
            .output()
            .unwrap();
        assert!(!output.status.success(), "{flags:?}");
        assert!(!home.path().join("out").exists());
    }
}
