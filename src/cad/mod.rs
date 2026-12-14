//! Optional, isolated Open CASCADE bridge. Neither scene JSON nor an input
//! part name is interpreted as a script, command line, or filesystem path.
use feta::{
    operations::{output_directory, read_scene, write_new, Fault, MAX_SCENE_BYTES},
    protocol::parse_unique,
    session::Session,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const HELP: &str = "feta cad build SCENE.json [--plan OPS.json] -o NEW.step|NEW.iges
feta cad import MODEL.step|MODEL.iges [--tolerance-mm N] -o NEW.json
Use boxes, ellipsoids, lathes and radial patterns for analytic CAD. Operations
include union, subtract, intersect, fillet and hollow. See docs/cad.md for setup.";
const SETUP: &str = "CAD requires Python with cadquery-ocp. Set FETA_CAD_PYTHON to its interpreter. See docs/cad.md";
const MAX_CAD_BYTES: u64 = 256 << 20;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    operations: Vec<Operation>,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    Union {
        target: String,
        tool: String,
        #[serde(default)]
        keep_tool: bool,
    },
    #[serde(alias = "difference")]
    Subtract {
        target: String,
        tool: String,
        #[serde(default)]
        keep_tool: bool,
    },
    #[serde(alias = "intersection")]
    Intersect {
        target: String,
        tool: String,
        #[serde(default)]
        keep_tool: bool,
    },
    Fillet {
        target: String,
        radius_mm: f64,
        axis: Option<String>,
    },
    Hollow {
        target: String,
        thickness_mm: f64,
        opening: Option<String>,
    },
}

fn operations(path: Option<&String>) -> Result<Vec<Operation>, Fault> {
    let Some(path) = path else { return Ok(vec![]) };
    let raw = bounded(Path::new(path), MAX_SCENE_BYTES)?;
    let plan: Plan = serde_json::from_value(parse_unique(&raw)?)?;
    if plan.operations.len() > 512 {
        return Err("CAD plan exceeds 512 operations".into());
    }
    for op in &plan.operations {
        match op {
            Operation::Fillet {
                radius_mm, axis, ..
            } if *radius_mm <= 0.
                || axis
                    .as_deref()
                    .is_some_and(|s| !matches!(s, "x" | "y" | "z")) =>
            {
                return Err("fillet needs a positive radius_mm and optional x, y or z axis".into())
            }
            Operation::Hollow {
                thickness_mm,
                opening,
                ..
            } if *thickness_mm <= 0.
                || opening
                    .as_deref()
                    .is_some_and(|s| !matches!(s, "+x" | "-x" | "+y" | "-y" | "+z" | "-z")) =>
            {
                return Err(
                    "hollow needs a positive thickness_mm and optional opening such as +y".into(),
                )
            }
            _ => {}
        }
    }
    Ok(plan.operations)
}

pub(crate) fn format(path: &str) -> Option<&'static str> {
    match Path::new(path)
        .extension()?
        .to_str()?
        .to_ascii_lowercase()
        .as_str()
    {
        "stp" | "step" => Some("step"),
        "igs" | "iges" => Some("iges"),
        _ => None,
    }
}

fn bounded(path: &Path, limit: u64) -> Result<Vec<u8>, Fault> {
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut data)?;
    if data.is_empty() || data.len() as u64 > limit {
        return Err(format!("expected a nonempty file of at most {} MiB", limit >> 20).into());
    }
    Ok(data)
}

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
    let mut source = fs::File::create(dir.join("kernel.py"))?;
    source.write_all(script.as_bytes())?;
    drop(source);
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
            return Err(format!("CAD kernel failed ({status}): {}", message.trim()).into());
        }
        if start.elapsed() > Duration::from_secs(300) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("CAD kernel exceeded five minutes".into());
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

pub(crate) fn import(input: &str, tolerance: f64) -> Result<Session, Fault> {
    if !(0.00001..=1000.).contains(&tolerance) {
        return Err("CAD tolerance must be 0.00001 to 1000 mm".into());
    }
    let ext = format(input).ok_or(HELP)?;
    let tmp = tempfile::tempdir()?;
    let source = format!("input.{ext}");
    fs::write(
        tmp.path().join(&source),
        bounded(Path::new(input), MAX_CAD_BYTES)?,
    )?;
    invoke(
        tmp.path(),
        include_str!("import.py"),
        &[&source, "scene.json", &tolerance.to_string()],
    )?;
    read_scene(&tmp.path().join("scene.json"))
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["-h"] || args == ["--help"] {
        return Ok(json!({"usage":HELP}));
    }
    let [action, input, flags @ .., flag, output] = args else {
        return Err(HELP.into());
    };
    let path = Path::new(output);
    if flag != "-o" {
        return Err(HELP.into());
    }
    output_directory(path)?;
    if path.try_exists()? {
        return Err("choose a new CAD output path".into());
    }
    let (bytes, mut result) = match action.as_str() {
        "build" => {
            let ext = format(output).ok_or(HELP)?;
            let plan = operations(match flags {
                [] => None,
                [f, p] if f == "--plan" => Some(p),
                _ => return Err(HELP.into()),
            })?;
            let scene = read_scene(Path::new(input))?.scene();
            if scene.parts.is_empty() {
                return Err("no CAD parts to export".into());
            }
            let tmp = tempfile::tempdir()?;
            let parts: Vec<_> = scene
                .parts
                .iter()
                .map(|p| json!({"name":p.name,"shape":p.shape}))
                .collect();
            let job = json!({"parts":parts,"operations":plan});
            fs::write(tmp.path().join("job.json"), serde_json::to_vec(&job)?)?;
            let name = format!("model.{ext}");
            invoke(tmp.path(), include_str!("build.py"), &["job.json", &name])?;
            let bytes = bounded(&tmp.path().join(name), MAX_CAD_BYTES)?;
            let report: Value = serde_json::from_slice(&bounded(
                &tmp.path().join("report.json"),
                MAX_SCENE_BYTES,
            )?)?;
            (
                bytes,
                json!({"format":ext,"operations":plan.len(),"parts":report}),
            )
        }
        "import" if output.ends_with(".json") => {
            let tolerance = match flags {
                [] => feta::reverse::DEFAULT_MM,
                [f, t] if f == "--tolerance-mm" => t.parse().map_err(|_| HELP)?,
                _ => return Err(HELP.into()),
            };
            let s = import(input, tolerance)?;
            let bytes = serde_json::to_vec(&s.scene())?;
            if bytes.len() as u64 > MAX_SCENE_BYTES {
                return Err("imported scene exceeds 8 MiB".into());
            }
            let mut summary = s.summary();
            summary["tolerance_mm"] = json!(tolerance);
            (bytes, summary)
        }
        _ => return Err(HELP.into()),
    };
    write_new(path, &bytes, |_| Ok(()))?;
    result["bytes"] = json!(bytes.len());
    result["path"] = json!(output);
    Ok(result)
}
