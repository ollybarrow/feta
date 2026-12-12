#[path = "controls/interrupt.rs"]
mod interrupt;
#[path = "controls/worker.rs"]
mod worker;
use serde_json::{json, Value};
use std::{
    env, fs,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;

#[test]
#[ignore = "subprocess entry point for tests/studio/relay.rs"]
fn mock_studio_tool() {
    worker::run();
}

struct Run {
    tmp: TempDir,
    child: Child,
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Run {
    fn start(mode: &str, args: &[&str]) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let codex = dir.join(format!("codex{}", env::consts::EXE_SUFFIX));
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/studio/relay.rs");
        let compiled = Command::new(env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
            .arg(source)
            .arg("-o")
            .arg(&codex)
            .status()
            .unwrap();
        assert!(compiled.success());
        let mut command = Command::new(env!("CARGO_BIN_EXE_feta"));
        command
            .args(["studio", "Make a panel", "-o", "out"])
            .args(args)
            .env("FETA_CODEX", &codex)
            .env("FETA_TEST_HOME", dir)
            .env("FETA_TEST_MODE", mode)
            .env("FETA_TEST_DRIVER", env::current_exe().unwrap())
            .stdout(Stdio::null())
            .current_dir(dir);
        if mode == "renderer" {
            command.arg("--blender").arg(&codex);
        }
        let child = command.spawn().unwrap();
        Self { tmp, child }
    }

    fn read(&self, name: &str) -> Value {
        let bytes = fs::read(self.tmp.path().join(name)).unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    fn wait(&mut self, path: &str) {
        let start = Instant::now();
        while !self.tmp.path().join(path).is_file() {
            assert!(
                self.child.try_wait().unwrap().is_none(),
                "exited before {path}"
            );
            assert!(start.elapsed().as_secs() < 120, "waiting for {path}");
            thread::sleep(Duration::from_millis(25));
        }
    }

    fn submit(&self, args: &[&str], success: bool) -> Value {
        let output = Command::new(env!("CARGO_BIN_EXE_feta"))
            .current_dir(self.tmp.path())
            .args(["live", "out"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.success(), success, "{output:?}");
        serde_json::from_slice(if success {
            &output.stdout
        } else {
            &output.stderr
        })
        .unwrap()
    }

    fn verify(&mut self, round: usize, revision: usize) {
        assert!(self.child.wait().unwrap().success());
        let status = self.read("out/status.json");
        assert_eq!(status["status"], "accepted");
        assert_eq!(status["round"], round);
        assert_eq!(status["revision"], revision);
        let control = self.read("out/control.json");
        assert_eq!(control["closed"], true);
        assert_eq!(control["consumed"], revision);
        assert_eq!(control["pending"], 0);
        let round = format!("out/rounds/{round:02}");
        assert_eq!(self.read(&format!("{round}/audit.json"))["pass"], true);
        assert_eq!(self.read(&format!("{round}/review.json"))["accept"], true);
        assert_eq!(
            fs::read(self.tmp.path().join(format!("{round}/model.glb"))).unwrap(),
            fs::read(self.tmp.path().join("out/model.glb")).unwrap()
        );
        self.submit(&["redirect", "Too late"], false);
    }
}

#[test]
fn paused_review_redirect_requires_new_audit_and_independent_review() {
    let mut run = Run::start("review", &[]);
    run.wait("reviewer-1.json");
    let paused = run.submit(&["pause"], true);
    assert_eq!(paused["paused"], true);
    assert_eq!(paused["measurements_frozen"], true);
    run.submit(&["redirect", "  "], false);
    run.submit(&["redirect", "Keep the height"], true);
    let queue = run.submit(&["redirect", "Green paint"], true);
    assert_eq!(queue["pending"], 2);
    run.wait("out/rounds/01/superseded.json");
    assert!(!run.tmp.path().join("repair-1.json").exists());
    run.submit(&["resume"], true);
    run.verify(3, 2);
    let repair = run.read("repair-1.json");
    assert_eq!(
        repair["redirects"],
        json!(["Keep the height", "Green paint"])
    );
    assert_eq!(
        run.read("reviewer-2.json")["redirects"],
        repair["redirects"]
    );
    assert_eq!(run.read("out/rounds/02/audit.json")["pass"], false);
    assert!(!run.tmp.path().join("out/rounds/02/review.json").exists());
    assert_eq!(
        run.read("out/measurements.json"),
        run.read("author-1.json")["measurements"]
    );
    assert_eq!(
        run.read("out/source/scene.json")["parts"][0]["color"],
        "#008800"
    );
}

#[test]
fn parallel_redirect_reuses_finished_component_and_rechecks_join() {
    let mut run = Run::start("components", &["--parallel", "2"]);
    run.wait("left-1.json");
    run.wait("out/components/right/01/scene.json");
    run.submit(&["redirect", "Green paint"], true);
    run.verify(2, 1);
    assert_eq!(run.read("left-2.json")["redirects"], json!(["Green paint"]));
    assert_eq!(run.read("out/components/right/status.json")["attempts"], 1);
    assert_eq!(
        run.read("repair-1.json")["redirects"],
        json!(["Green paint"])
    );
    assert_eq!(
        run.read("out/source/scene.json")["parts"][0]["color"],
        "#008800"
    );
}
