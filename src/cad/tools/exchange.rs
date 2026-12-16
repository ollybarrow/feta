//! Only trusted file names in private staging directories are ever read.
//! A server-side destination is explicit, optional and must be new.
use super::{take_design, Fault, History, Options, Session};
use crate::{
    cad::{self, engineer},
    operations::{output_directory, write_new, MAX_SCENE_BYTES},
    reverse::DEFAULT_MM,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::path::Path;

// Leave room for a base64 round trip in an 8 MiB tool request.
const INLINE_LIMIT: u64 = (MAX_SCENE_BYTES - 1024) / 4 * 3;

fn format(args: &Value, default: &str) -> Result<&'static str, Fault> {
    match args.get("format").map_or(Some(default), Value::as_str) {
        Some("step" | "stp") => Ok("step"),
        Some("iges" | "igs") => Ok("iges"),
        _ => Err("expected step or iges".into()),
    }
}

fn tolerance(args: &Value) -> Result<f64, Fault> {
    let value = args
        .get("toleranceMm")
        .map_or(Some(DEFAULT_MM), Value::as_f64)
        .ok_or("toleranceMm must be a number")?;
    cad::check_tolerance(value)?;
    Ok(value)
}

fn embed(out: &mut Value, bytes: &[u8], filename: &str) -> Result<(), Fault> {
    if bytes.len() as u64 > INLINE_LIMIT {
        return Err(
            "artifact too large to return inline, choose a new file or directory instead".into(),
        );
    }
    out["filename"] = json!(filename);
    out["mimeType"] = json!(match filename {
        "model.step" => "model/step",
        "model.iges" => "model/iges",
        "model.glb" | "motion.glb" => "model/gltf-binary",
        "preview.png" => "image/png",
        _ => return Err("unknown CAD artifact".into()),
    });
    out["bytes"] = json!(bytes.len());
    out["dataBase64"] = Value::String(STANDARD.encode(bytes));
    Ok(())
}

pub(super) fn build(s: &Session, mut args: Value) -> Result<Value, Fault> {
    let path = args
        .get("path")
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .ok_or("expected a CAD output path")
        })
        .transpose()?;
    let ext = if let Some(path) = &path {
        let ext = cad::format(path).ok_or("CAD path must end in .step, .stp, .iges or .igs")?;
        if format(&args, ext)? != ext {
            return Err("CAD format must match output path".into());
        }
        output_directory(Path::new(path))?;
        if Path::new(path).try_exists()? {
            return Err("choose a new CAD output file".into());
        }
        ext
    } else {
        format(&args, "step")?
    };
    let (bytes, mut out) = if args.get("design").is_some() {
        if args.get("plan").is_some() {
            return Err("plan is for native scenes. Use CAD features in a design".into());
        }
        let mut history = History::new(take_design(&mut args)?, Options::from_args(&args, false)?)?;
        let bytes = history.build(ext)?;
        let report = history.report;
        (
            bytes,
            json!({"format":ext,"parts":report["parts"],"outputs":report["outputs"]}),
        )
    } else {
        if args.get("overrides").is_some() {
            return Err("overrides require a CAD design".into());
        }
        let plan = cad::operations(args.get_mut("plan").map(Value::take))?;
        cad::build_scene(s.scene(), plan, ext)?
    };
    if let Some(path) = path {
        write_new(Path::new(&path), &bytes, |_| Ok(()))?;
        out["path"] = json!(path);
        out["bytes"] = json!(bytes.len());
    } else {
        embed(&mut out, &bytes, &format!("model.{ext}"))?;
    }
    Ok(out)
}

pub(super) fn import(args: Value) -> Result<Value, Fault> {
    let ext = format(&args, "")?;
    let tolerance = tolerance(&args)?;
    let encoded = args["dataBase64"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("supply dataBase64 with a complete STEP or IGES file")?;
    let bytes = STANDARD.decode(encoded).map_err(|_| "invalid CAD base64")?;
    let session = cad::decode(&bytes, ext, tolerance)?;
    let scene: Value = serde_json::from_slice(&cad::scene_bytes(&session, None)?)?;
    Ok(json!({"format":ext,"toleranceMm":tolerance,"scene":scene}))
}

pub(super) fn bundle(op: &str, mut args: Value) -> Result<Value, Fault> {
    let design = take_design(&mut args)?;
    let dest = args
        .get("dir")
        .map(|v| {
            v.as_str()
                .filter(|dir| !dir.is_empty())
                .map(Path::new)
                .ok_or("expected a new output directory")
        })
        .transpose()?;
    let artifact = match args.get("artifact") {
        None => None,
        Some(_) if dest.is_some() => return Err("choose one of dir or artifact".into()),
        Some(value) => match value.as_str() {
            Some(name @ ("model.step" | "preview.png" | "model.glb")) => Some(name),
            Some("motion.glb")
                if op == "run_engineering_loop" && args["plan"]["motion"].is_object() =>
            {
                Some("motion.glb")
            }
            _ => {
                return Err(
                    "choose model.step, model.glb, preview.png or a verified motion.glb".into(),
                )
            }
        },
    };
    // A directory request publishes via the CLI's normal no-clobber path.
    // An inline request reads just the selected outputs from private staging.
    let tmp;
    let mut out = if op == "run_engineering_loop" {
        if let Some(dir) = dest {
            return engineer::execute(design, args["plan"].clone(), dir);
        }
        tmp = tempfile::tempdir()?;
        let report = engineer::evaluate_plan(&design, &args["plan"], tmp.path())?;
        if report["pass"] != true {
            return Err(Fault {
                code: "engineering_failed".into(),
                message: "No design passed. Inspect error.report.attempts for details.".into(),
                report: Some(report),
            });
        }
        json!({"report":report})
    } else {
        let mut history = History::new(design, Options::from_args(&args, false)?)?;
        let tolerance = tolerance(&args)?;
        if let Some(dir) = dest {
            return cad::rebuild_history(history, tolerance, dir);
        }
        tmp = tempfile::tempdir()?;
        cad::stage_rebuild(tmp.path(), &mut history, tolerance)?;
        json!({"outputs":history.report["outputs"],"parts":history.report["parts"]})
    };
    let dir = tmp.path();
    for (key, name) in [("design", "design.json"), ("scene", "scene.json")] {
        out[key] = serde_json::from_slice(&cad::bounded(&dir.join(name), MAX_SCENE_BYTES)?)?;
    }
    if let Some(name) = artifact {
        let bytes = cad::bounded(&dir.join(name), INLINE_LIMIT)?;
        embed(&mut out, &bytes, name)?;
    }
    Ok(out)
}
