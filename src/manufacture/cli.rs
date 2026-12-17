use super::{repaired_copy, screen, validate_limits, Fault};
use crate::operations::{read_scene, write_new};
use serde_json::{json, Value};
use std::path::Path;

pub const HELP: &str =
    "feta manufacture SCENE.json [--wall-mm N] [--overhang-deg N] [--repair NEW.json]
Check each part for watertightness, winding, sampled wall thickness (default 0.8 mm)
and downward overhangs (default 45 degrees from vertical, Y up). Inspect pass and
issues in the JSON report. --repair writes a new scene with conservative mesh edits.";

struct Options<'a> {
    wall: f64,
    angle: f64,
    repair: Option<&'a Path>,
}

fn options(args: &[String]) -> Result<Options<'_>, Fault> {
    let (mut wall, mut angle, mut repair) = (None, None, None);
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let value = iter.next().ok_or(HELP)?;
        match flag.as_str() {
            "--wall-mm" if wall.is_none() => wall = Some(value.parse::<f64>().map_err(|_| HELP)?),
            "--overhang-deg" if angle.is_none() => {
                angle = Some(value.parse::<f64>().map_err(|_| HELP)?)
            }
            "--repair" if repair.is_none() => repair = Some(Path::new(value)),
            _ => return Err(HELP.into()),
        }
    }
    let wall = wall.unwrap_or(0.8);
    let angle = angle.unwrap_or(45.);
    validate_limits(wall, angle)?;
    if repair.is_some_and(|p| p.extension().and_then(|x| x.to_str()) != Some("json")) {
        return Err("repair requires a new .json output path".into());
    }
    Ok(Options {
        wall,
        angle,
        repair,
    })
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    let (input, flags) = args.split_first().ok_or(HELP)?;
    if input == "--help" || input == "-h" {
        return Ok(json!({"usage":HELP}));
    }
    let options = options(flags)?;
    let session = read_scene(Path::new(input))?;
    let before = screen(&session, options.wall, options.angle)?;
    let Some(output) = options.repair else {
        return Ok(before);
    };

    let (data, changes) = repaired_copy(&session)?;
    drop(session);
    let mut report = Value::Null;
    write_new(output, &data, |path| {
        let repaired = read_scene(path).map_err(|e| e.message)?;
        report = screen(&repaired, options.wall, options.angle).map_err(|e| e.message)?;
        Ok(())
    })?;
    report["repair"] = json!({"path":output,"changes":changes});
    report["before"] = before;
    Ok(report)
}
