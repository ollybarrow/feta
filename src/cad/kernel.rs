//! Isolated Open CASCADE process and its bundled Python sources.
use super::{bounded, read_scene, Fault, Session, MAX_SCENE_BYTES};
use serde_json::{json, Value};
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const SETUP: &str = "CAD requires Python with cadquery-ocp. Set FETA_CAD_PYTHON to its interpreter. See docs/cad.md";
pub(super) const MAX_CAD_BYTES: u64 = 256 << 20;

fn python() -> PathBuf {
    if let Some(path) = env::var_os("FETA_CAD_PYTHON") {
        let path = PathBuf::from(path);
        // Resolve a relative venv path before changing the child's directory.
        // Canonicalizing the symlink itself would discard the virtual environment.
        if path.components().count() > 1 && path.is_relative() {
            if let Ok(dir) = env::current_dir() {
                return dir.join(path);
            }
        }
        return path;
    }
    if let Some(home) = env::home_dir() {
        let path = home.join(".local/share/feta/cad").join(if cfg!(windows) {
            "Scripts/python.exe"
        } else {
            "bin/python"
        });
        if path.is_file() {
            return path;
        }
    }
    if cfg!(windows) {
        "python".into()
    } else {
        "python3".into()
    }
}

// The kernel logs transfer details to stdout. Keep CLI stdout exclusively JSON,
// bound diagnostics, and ensure even a failed kernel leaves no partial output.
fn invoke(dir: &Path, script: &str, args: &[&str]) -> Result<(), Fault> {
    fs::write(dir.join("kernel.py"), script)?;
    let errors = dir.join("error.log");
    let mut child = Command::new(python())
        .current_dir(dir)
        .args(["-I", "-B", "kernel.py"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(fs::File::create(&errors)?)
        .spawn()
        .map_err(|e| format!("{SETUP} ({e})"))?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(());
            }
            let mut message = Vec::new();
            fs::File::open(&errors)?
                .take(4096)
                .read_to_end(&mut message)?;
            let message = String::from_utf8_lossy(&message);
            if message.contains("ModuleNotFoundError") {
                return Err(SETUP.into());
            }
            return Err(Fault {
                code: "cad_kernel".into(),
                message: format!("CAD kernel failed ({status}): {}", message.trim()),
                report: None,
            });
        }
        if start.elapsed() > Duration::from_secs(300) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("CAD kernel exceeded five minutes".into());
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

// A packaged executable needs no files from the source checkout. Stage each
// script with just the helper modules it uses, inside the same private directory.
fn stage_helpers(dir: &Path, modules: &[(&str, &str)]) -> Result<(), Fault> {
    let package = dir.join("feta_occt");
    fs::create_dir(&package)?;
    fs::write(
        package.join("__init__.py"),
        include_str!("feta_occt/__init__.py"),
    )?;
    for (name, source) in modules {
        fs::write(package.join(name), source)?;
    }
    Ok(())
}

pub(super) fn decode(bytes: &[u8], ext: &str, tolerance: f64) -> Result<Session, Fault> {
    let tmp = tempfile::tempdir()?;
    stage_helpers(
        tmp.path(),
        &[
            ("reader.py", include_str!("feta_occt/reader.py")),
            ("recognition.py", include_str!("feta_occt/recognition.py")),
        ],
    )?;
    let source = format!("input.{ext}");
    fs::write(tmp.path().join(&source), bytes)?;
    invoke(
        tmp.path(),
        include_str!("import.py"),
        &[&source, "scene.json", &tolerance.to_string()],
    )?;
    read_scene(&tmp.path().join("scene.json"))
}

pub(super) fn build_job(job: Value, ext: &str) -> Result<(Vec<u8>, Value), Fault> {
    let tmp = tempfile::tempdir()?;
    stage_helpers(
        tmp.path(),
        &[
            ("solids.py", include_str!("feta_occt/solids.py")),
            ("modifiers.py", include_str!("feta_occt/modifiers.py")),
            ("spine.py", include_str!("feta_occt/spine.py")),
        ],
    )?;
    if job.get("features").is_some() {
        fs::write(tmp.path().join("profiles.py"), include_str!("profiles.py"))?;
    }
    fs::write(tmp.path().join("job.json"), serde_json::to_vec(&job)?)?;
    let name = format!("model.{ext}");
    invoke(tmp.path(), include_str!("build.py"), &["job.json", &name])?;
    let bytes = bounded(&tmp.path().join(name), MAX_CAD_BYTES)?;
    let report =
        serde_json::from_slice(&bounded(&tmp.path().join("report.json"), MAX_SCENE_BYTES)?)?;
    Ok((bytes, report))
}

/// Explicit discovery probe. Use the same isolated interpreter and timeout
/// as real builds, without opening a user design or installing packages.
pub(crate) fn probe() -> Value {
    let result = tempfile::tempdir().map_err(Fault::from).and_then(|dir| {
        invoke(dir.path(), "from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox\nBRepPrimAPI_MakeBox(1.,1.,1.).Shape()\n", &[])
    });
    match result {
        Ok(()) => json!({"available":true}),
        Err(_) => json!({"available":false,"setup":SETUP}),
    }
}
