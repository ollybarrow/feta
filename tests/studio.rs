#[path = "studio/focal.rs"]
mod focal;
#[path = "studio/mock.rs"]
mod mock;
#[path = "studio/registration.rs"]
mod registration;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

#[test]
#[ignore = "subprocess entry point for the studio test tools"]
fn mock_studio_tool() {
    mock::run()
}

fn make_tools(dir: &Path) {
    let codex = tool(dir, "codex");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/studio/relay.rs");
    let result = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .arg(source)
        .arg("-o")
        .arg(&codex)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    fs::copy(codex, tool(dir, "blender")).unwrap();
}

fn tool(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{}{}", name, std::env::consts::EXE_SUFFIX))
}

struct Run {
    tmp: TempDir,
    output: Output,
    events: Vec<Value>,
}
impl Run {
    fn dir(&self) -> PathBuf {
        self.tmp.path().join("out")
    }
    fn error(&self) -> String {
        String::from_utf8_lossy(&self.output.stderr).into_owned()
    }
    fn roles(&self) -> Vec<&str> {
        self.events
            .iter()
            .map(|e| e["role"].as_str().unwrap())
            .collect()
    }
    fn status(&self) -> Value {
        serde_json::from_slice(&fs::read(self.dir().join("status.json")).unwrap()).unwrap()
    }
}

fn run(mode: &str) -> Run {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    make_tools(dir);
    let ref_img = dir.join("input.png");
    let image = std::io::BufWriter::new(fs::File::create(&ref_img).unwrap());
    let mut writer = png::Encoder::new(image, 1, 1).write_header().unwrap();
    writer.write_image_data(&[255]).unwrap();
    writer.finish().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_feta"));
    command
        .args([
            "studio",
            "A pocket camera with a folding handle",
            "--reference",
        ])
        .arg(&ref_img);
    if mode == "style" {
        let style = dir.join("exemplar.png");
        let mut writer = png::Encoder::new(fs::File::create(&style).unwrap(), 1, 1)
            .write_header()
            .unwrap();
        writer.write_image_data(&[22]).unwrap();
        writer.finish().unwrap();
        command.arg("--style").arg(style);
    }
    let output = command
        .args(["-o", "out", "--blender"])
        .arg(tool(dir, "blender"))
        .env("FETA_CODEX", tool(dir, "codex"))
        .env("FETA_TEST_HOME", dir)
        .env("FETA_TEST_MODE", mode)
        .env("FETA_TEST_DRIVER", std::env::current_exe().unwrap())
        .current_dir(dir)
        .output()
        .unwrap();
    let events = fs::read_to_string(dir.join("events.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    Run {
        tmp,
        output,
        events,
    }
}

#[test]
fn one_command_revises_and_reviews_the_rebuilt_glb_before_publishing() {
    let r = run("repair");
    assert!(r.output.status.success(), "{}", r.error());
    assert_eq!(
        r.roles(),
        [
            "author", "renderer", "finisher", "renderer", "reviewer", "repair", "renderer",
            "reviewer"
        ]
    );
    let inputs = r.dir().join("inputs");
    let reference = inputs.join("reference-1.png").canonicalize().unwrap();
    assert_eq!(
        fs::read(&reference).unwrap(),
        fs::read(r.tmp.path().join("input.png")).unwrap()
    );
    assert_eq!(
        fs::read_to_string(inputs.join("brief.txt")).unwrap(),
        "A pocket camera with a folding handle"
    );
    let mut last_views = None;
    for event in &r.events {
        if event["role"] == "renderer" {
            last_views = Some(Path::new(event["views"].as_str().unwrap()));
            continue;
        }
        let attached: Vec<_> = event["images"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| Path::new(p.as_str().unwrap()))
            .collect();
        assert!(attached.contains(&reference.as_path()));
        if let Some(views) = last_views {
            assert!(attached.contains(&views.join("board.png").as_path()));
        }
    }
    let dir = r.dir();
    assert_eq!(r.status()["status"], "accepted");
    assert_eq!(
        fs::read(dir.join("rounds/02/model.glb")).unwrap(),
        fs::read(dir.join("model.glb")).unwrap()
    );
    assert!(dir.join("preview.png").is_file());
    assert!(dir.join("source/scene.json").is_file());
}

#[test]
fn rejected_last_round_has_editable_sources_and_no_accepted_export() {
    let r = run("exhaust");
    assert!(!r.output.status.success());
    assert_eq!(
        r.roles().iter().filter(|&&s| s == "reviewer").count(),
        4,
        "{}",
        r.error()
    );
    assert_eq!(r.status()["status"], "unapproved");
    assert!(r.dir().join("source/scene.json").is_file());
    assert!(!r.dir().join("model.glb").exists());
}

#[test]
fn stale_outputs_cannot_satisfy_a_later_review() {
    for mode in ["stale-model", "stale-view", "copy-rejected"] {
        let r = run(mode);
        assert!(!r.output.status.success(), "{mode}");
        assert!(!r.dir().join("model.glb").exists());
        assert_eq!(
            r.roles().iter().filter(|&&s| s == "reviewer").count(),
            1,
            "{}: {}",
            mode,
            r.error()
        );
    }
}

#[test]
fn malformed_reviewer_verdict_retries_only_the_review_of_the_same_export() {
    let r = run("format");
    assert!(r.output.status.success(), "{}", r.error());
    assert_eq!(
        r.roles(),
        ["author", "renderer", "finisher", "renderer", "reviewer", "reviewer"]
    );
    assert_eq!(r.status()["round"], 1);
    assert_eq!(r.events[4]["images"], r.events[5]["images"]);
    assert_eq!(
        fs::read(r.dir().join("rounds/01/model.glb")).unwrap(),
        fs::read(r.dir().join("model.glb")).unwrap()
    );
}
