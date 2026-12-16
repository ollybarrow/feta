//! Optional, isolated Open CASCADE bridge. Neither scene JSON nor an input
//! part name is interpreted as a script, command line, or filesystem path.
mod edit;
mod engineer;
mod feature;
mod history;
mod sketch;
pub(crate) mod tools;

use crate::{
    operations::{output_directory, read_scene, write_new, Fault, MAX_SCENE_BYTES},
    protocol::parse_unique,
    session::Session,
};
use edit::Options;
use history::History;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const HELP: &str = "feta cad solve DESIGN.json [OPTIONS]
feta cad history DESIGN.json [OPTIONS]
feta cad engineer DESIGN.json PLAN.json -o NEW_DIR
feta cad edit DESIGN.json [OPTIONS] -o NEW.json
feta cad build DESIGN.json [OPTIONS] -o NEW.step|NEW.iges
feta cad rebuild DESIGN.json [OPTIONS] [--tolerance-mm N] -o NEW_DIR
OPTIONS: [--edits FILE.json] [--set NAME=NUMBER]... [--suppress ID|--enable ID]... [--through BODY]
Solve and history show solved sketch points, residuals and degrees of freedom offline. Rebuild emits the editable design,
measured history, STEP, Feta scene, Packed GLB and PNG. See docs/parametric-cad.md and docs/engineering-loop.md.
feta cad build SCENE.json [--plan OPS.json] -o NEW.step|NEW.iges
feta cad import MODEL.step|MODEL.iges [--tolerance-mm N] -o NEW.json
See docs/cad.md for Open CASCADE setup and scene operations.";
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

fn operations(value: Option<Value>) -> Result<Vec<Operation>, Fault> {
    let Some(value) = value else {
        return Ok(vec![]);
    };
    if !value.is_object() {
        return Err("expected a CAD operations plan object".into());
    }
    let plan: Plan = serde_json::from_value(value)?;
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

pub fn format(path: &str) -> Option<&'static str> {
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

fn read_json(path: &str) -> Result<Value, Fault> {
    Ok(parse_unique(&bounded(Path::new(path), MAX_SCENE_BYTES)?)?)
}

fn check_tolerance(tolerance: f64) -> Result<(), Fault> {
    if !(0.00001..=1000.).contains(&tolerance) {
        return Err("CAD tolerance must be 0.00001 to 1000 mm".into());
    }
    Ok(())
}

pub fn import(input: &str, tolerance: f64) -> Result<Session, Fault> {
    check_tolerance(tolerance)?;
    let ext = format(input).ok_or(HELP)?;
    decode(&bounded(Path::new(input), MAX_CAD_BYTES)?, ext, tolerance)
}

fn decode(bytes: &[u8], ext: &str, tolerance: f64) -> Result<Session, Fault> {
    let tmp = tempfile::tempdir()?;
    let source = format!("input.{ext}");
    fs::write(tmp.path().join(&source), bytes)?;
    invoke(
        tmp.path(),
        include_str!("import.py"),
        &[&source, "scene.json", &tolerance.to_string()],
    )?;
    read_scene(&tmp.path().join("scene.json"))
}

fn build_job(job: Value, ext: &str) -> Result<(Vec<u8>, Value), Fault> {
    let tmp = tempfile::tempdir()?;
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

fn build(input: &str, flags: &[String], ext: &str) -> Result<(Vec<u8>, Value), Fault> {
    let value = read_json(input)?;
    if value.get("features").is_some() {
        let mut history = History::new(value, Options::parse(flags, false)?)?;
        let bytes = history.build(ext)?;
        return Ok((bytes, history.report));
    }
    let plan = operations(match flags {
        [] => None,
        [f, p] if f == "--plan" => Some(read_json(p)?),
        _ => return Err(HELP.into()),
    })?;
    let scene = if value.get("scene").is_some() {
        crate::project::session(&serde_json::from_value(value)?)?.scene()
    } else {
        let mut session = Session::default();
        session.load(serde_json::from_value(value)?)?;
        session.scene()
    };
    build_scene(scene, plan, ext)
}

fn build_scene(
    scene: crate::model::Scene,
    plan: Vec<Operation>,
    ext: &str,
) -> Result<(Vec<u8>, Value), Fault> {
    if scene.parts.is_empty() {
        return Err("no CAD parts to export".into());
    }
    let parts: Vec<_> = scene
        .parts
        .iter()
        .map(|p| json!({"name":p.name,"shape":p.shape}))
        .collect();
    let (bytes, report) = build_job(json!({"parts":parts,"operations":plan}), ext)?;
    Ok((
        bytes,
        json!({"format":ext,"operations":plan.len(),"parts":report}),
    ))
}

fn scene_bytes(s: &Session, name: Option<&str>) -> Result<Vec<u8>, Fault> {
    let mut scene = s.scene();
    if let Some(name) = name {
        scene.name = name.to_owned();
    }
    let bytes = serde_json::to_vec(&scene)?;
    if bytes.len() as u64 > MAX_SCENE_BYTES {
        return Err("imported scene exceeds 8 MiB".into());
    }
    Ok(bytes)
}

// Use the actual exported STEP for all sampled artifacts. Failed transfer,
// tessellation, or rendering must leave the entire destination unpublished.
fn rebuild(input: &str, flags: &[String], dest: &Path) -> Result<Value, Fault> {
    let options = Options::parse(flags, true)?;
    let tolerance = options.tolerance.unwrap_or(crate::reverse::DEFAULT_MM);
    let history = History::new(read_json(input)?, options)?;
    rebuild_history(history, tolerance, dest)
}

fn rebuild_history(mut history: History, tolerance: f64, dest: &Path) -> Result<Value, Fault> {
    if dest.try_exists()? {
        return Err("choose a new CAD output directory".into());
    }
    let tmp = tempfile::Builder::new()
        .prefix(".feta-cad-")
        .tempdir_in(output_directory(dest)?)?;
    stage_rebuild(tmp.path(), &mut history, tolerance)?;
    publish(tmp, dest)?;
    Ok(
        json!({"dir":dest,"outputs":history.report["outputs"],"parts":history.report["parts"],
        "files":["design.json","model.step","history.json","scene.json","model.glb","preview.png"]}),
    )
}

fn stage_rebuild(dir: &Path, history: &mut History, tolerance: f64) -> Result<(), Fault> {
    let step = history.build("step")?;
    let s = decode(&step, "step", tolerance)?;
    write_bundle(dir, history, &step, &s, tolerance)
}

fn write_bundle(
    dir: &Path,
    history: &mut History,
    step: &[u8],
    s: &Session,
    tolerance: f64,
) -> Result<(), Fault> {
    fs::write(dir.join("design.json"), history.document()?)?;
    fs::write(dir.join("model.step"), step)?;
    fs::write(
        dir.join("scene.json"),
        scene_bytes(s, history.report["name"].as_str())?,
    )?;
    let meshes = s.meshes();
    fs::write(dir.join("model.glb"), crate::glb::packed(&meshes)?)?;
    fs::write(
        dir.join("preview.png"),
        crate::preview::png_with_background(
            &meshes,
            "iso",
            640,
            crate::inspect::Background::Transparent,
        )?,
    )?;
    history.report["tolerance_mm"] = json!(tolerance);
    fs::write(
        dir.join("history.json"),
        serde_json::to_vec_pretty(&history.report)?,
    )?;
    Ok(())
}

fn publish(tmp: tempfile::TempDir, dest: &Path) -> Result<(), Fault> {
    if dest.try_exists()? {
        return Err("CAD output appeared during rebuild".into());
    }
    fs::rename(tmp.path(), dest)?;
    Ok(())
}

pub use engineer::run as engineer_cli;

pub fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["-h"] || args == ["--help"] {
        return Ok(json!({"usage":HELP}));
    }
    if let [action, input, flags @ ..] = args {
        if action == "engineer" {
            return engineer::run(&args[1..]);
        }
        if action == "history" || action == "solve" {
            return Ok(History::new(read_json(input)?, Options::parse(flags, false)?)?.report);
        }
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
        "rebuild" => return rebuild(input, flags, path),
        "edit" if output.ends_with(".json") => {
            let history = History::new(read_json(input)?, Options::parse(flags, false)?)?;
            (history.document()?, history.report)
        }
        "build" => build(input, flags, format(output).ok_or(HELP)?)?,
        "import" if output.ends_with(".json") => {
            let tolerance = match flags {
                [] => crate::reverse::DEFAULT_MM,
                [f, t] if f == "--tolerance-mm" => t.parse().map_err(|_| HELP)?,
                _ => return Err(HELP.into()),
            };
            let s = import(input, tolerance)?;
            let mut summary = s.summary();
            summary["tolerance_mm"] = json!(tolerance);
            (scene_bytes(&s, None)?, summary)
        }
        _ => return Err(HELP.into()),
    };
    write_new(path, &bytes, |_| Ok(()))?;
    result["bytes"] = json!(bytes.len());
    result["path"] = json!(output);
    Ok(result)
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
