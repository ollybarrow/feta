//! Opt-in comparison on a real model. The normal renderer, importers and
//! servers never discover executables, run Bazel, or depend on this command.
mod native;
mod process;

use crate::{mechanical_cli, video_cli};
use feta::{
    inspect::import,
    operations::{read_scene, write_new, Fault},
};
use serde_json::{json, Value};
use std::path::Path;

const USAGE: &str = "feta kernel SCENE.json|MODEL.glb [--storyboard PLAN.json] [--compare PROGRAM] [--request NEW.fk]";

pub fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        return Ok(json!({
            "usage":USAGE,
            "guide":"docs/rattle.md",
            "scope":"Indexed mesh bounds, box pairs and optional camera cuts",
            "compare":"Only select a trusted local executable. Comparison requires exact output and successful exit."
        }));
    }
    let (mut executable, mut plan, mut request) = (None, None, None);
    let mut options = args[1..].iter();
    while let Some(flag) = options.next() {
        let slot = match flag.as_str() {
            "--storyboard" => &mut plan,
            "--compare" => &mut executable,
            "--request" => &mut request,
            _ => return Err(USAGE.into()),
        };
        let value = options.next().ok_or(USAGE)?;
        if value.is_empty() || value.starts_with("--") || slot.replace(value.as_str()).is_some() {
            return Err(USAGE.into());
        }
    }

    let mut lengths = Vec::new();
    if let Some(path) = plan {
        let board = video_cli::source::read(path)?;
        board.validate()?;
        lengths.extend(board.shots.iter().map(|s| s.frames));
    }
    let path = &args[0];
    let mut check = match Path::new(path).extension().and_then(|s| s.to_str()) {
        Some("glb") => {
            let input = import::glb(&mechanical_cli::read(path)?)?;
            native::measure(&input.meshes.iter().collect::<Vec<_>>(), &lengths)?
        }
        Some("json") => native::measure(&read_scene(Path::new(path))?.meshes(), &lengths)?,
        _ => return Err(USAGE.into()),
    };

    if let Some(program) = executable {
        process::compare(Path::new(program), &check.request, &check.expected)?;
        check.report["comparison"] = json!({
            "status":"matched", "program":program, "bytesCompared":check.expected.len()
        });
    }
    if let Some(file) = request {
        write_new(Path::new(file), &check.request, |_| Ok(()))?;
        check.report["request"] = json!({"path":file,"bytes":check.request.len()});
    }
    Ok(check.report)
}
