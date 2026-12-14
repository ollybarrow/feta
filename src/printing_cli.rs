use feta::{
    operations::{read_scene, Fault},
    printing::{self, Settings},
    protocol::parse_unique,
};
use serde_json::{json, Map, Value};
use std::{fs, io::Read, path::Path};

const HELP:&str="feta print profiles
feta print estimate MODEL [OPTIONS]
feta print [prepare] MODEL [OPTIONS] -o NEW_DIR
feta print slice MODEL [OPTIONS] -o NEW_DIR
feta print inspect FILE.gcode|FILE.sl1 [OPTIONS] [-o NEW.html]

MODEL accepts a Feta scene or snapshot, STL, 3MF, OBJ, static GLB or CAD file.
Use --profile FILE.json for settings, then override individual fields.
  --preset standard|fine|draft|strong|resin   --material pla|petg|abs|asa|nylon|tpu|resin
  --bed-mm 220x220x250   --orientation keep|auto|+x|-x|+y|-y|+z|-z
  --part NAME (repeatable)   --separate   --copies N   --scale N
  --gap-mm N   --margin-mm N   --repair   --wall-mm N   --overhang-deg N
  --layer-mm N   --supports none|bed|everywhere   --density N   --price-kg N
  FDM: --nozzle-mm N   --filament-mm N   --infill PERCENT   --walls N
  --solid-layers N   --pattern gyroid|grid|rectilinear|cubic|honeycomb|concentric|triangles|lightning
  --brim-mm N   --skirt-loops N   --raft-layers N   --speed-mm-s N   --retract-mm N
  --temperature-c N   --bed-temperature-c N   --firmware marlin|marlin2|klipper|reprapfirmware
  Resin: --pixels 1920x1080   --exposure-s N   --initial-exposure-s N   --pad
Prepare runs locally in Rust. Slice calls local PrusaSlicer. Verify profiles and paths before use.
See docs/printing.md for units, safety and limits.";

fn profile(file: &str) -> Result<Map<String, Value>, Fault> {
    let mut bytes = vec![];
    fs::File::open(file)?.take(65537).read_to_end(&mut bytes)?;
    if bytes.len() > 65536 {
        return Err("printer profile exceeds 64 KiB".into());
    }
    let Value::Object(obj) = parse_unique(&bytes)? else {
        return Err("printer profile must be an object".into());
    };
    Ok(obj)
}

fn number(s: &str) -> Result<Value, Fault> {
    serde_json::from_str::<serde_json::Number>(s)
        .map(Value::Number)
        .map_err(|_| format!("expected a number, got {s:?}").into())
}

fn options(args: &[String], resin: bool) -> Result<Settings, Fault> {
    let mut opts = Map::new();
    let mut file = None;
    let mut parts = vec![];
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut next = || {
            iter.next()
                .ok_or_else(|| format!("missing value for {flag}"))
        };
        let mut key = flag.strip_prefix("--").ok_or(HELP)?.replace('-', "_");
        let value = match key.as_str() {
            "profile" if file.is_none() => {
                file = Some(profile(next()?)?);
                continue;
            }
            "part" => {
                parts.push(next()?);
                continue;
            }
            "repair" | "separate" | "pad" => json!(true),
            "auto_orient" => {
                key = "orientation".into();
                json!("auto")
            }
            "preset" | "material" | "process" | "orientation" | "supports" | "pattern"
            | "firmware" => json!(next()?),
            "bed_mm" | "bed" | "pixels" => {
                if key == "bed" {
                    key = "bed_mm".into();
                }
                Value::Array(
                    next()?
                        .split(['x', 'X', ','])
                        .map(number)
                        .collect::<Result<_, _>>()?,
                )
            }
            "infill" => {
                key = "infill_percent".into();
                number(next()?.trim_end_matches('%'))?
            }
            "gap_mm" | "margin_mm" | "scale" | "copies" | "wall_mm" | "overhang_deg"
            | "density" | "price_kg" | "nozzle_mm" | "filament_mm" | "layer_mm"
            | "infill_percent" | "walls" | "solid_layers" | "brim_mm" | "skirt_loops"
            | "raft_layers" | "speed_mm_s" | "retract_mm" | "temperature_c"
            | "bed_temperature_c" | "exposure_s" | "initial_exposure_s" => number(next()?)?,
            _ => {
                return Err(
                    format!("unexpected print option {flag:?}, see feta print --help").into(),
                )
            }
        };
        if opts.insert(key, value).is_some() {
            return Err(format!("duplicate option {flag}").into());
        }
    }
    let mut values = file.unwrap_or_default();
    if resin {
        values.entry("preset").or_insert(json!("resin"));
    }
    // Never silently reuse the old material's heat and flow settings.
    if let Some(Value::String(material)) = opts.get("material") {
        let old = values
            .get("material")
            .and_then(Value::as_str)
            .unwrap_or("pla");
        if !old.eq_ignore_ascii_case(material) {
            for key in [
                "density",
                "temperature_c",
                "bed_temperature_c",
                "speed_mm_s",
            ] {
                values.remove(key);
            }
        }
    }
    values.extend(opts);
    if !parts.is_empty() {
        values.insert("parts".into(), json!(parts));
    }
    Ok(Settings::resolve(Value::Object(values))?)
}

pub fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty()
        || args == ["--help"]
        || args == ["-h"]
        || args.last().is_some_and(|v| v == "--help")
    {
        return Ok(json!({"usage":HELP}));
    }
    if args == ["profiles"] {
        return Ok(printing::profiles());
    }
    let (action, rest) = match args[0].as_str() {
        a @ ("slice" | "prepare" | "estimate" | "inspect") => (a, &args[1..]),
        _ => ("prepare", args),
    };
    let (input, flags) = rest.split_first().ok_or(HELP)?;
    let (flags, dest) = match flags {
        [opts @ .., o, path] if o == "-o" => (opts, Some(Path::new(path))),
        _ => (flags, None),
    };
    let ext = Path::new(input)
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let settings = options(
        flags,
        action == "inspect" && matches!(ext.as_str(), "sl1" | "sl1s"),
    )?;
    if action == "inspect" {
        return printing::inspect(Path::new(input), &settings, dest);
    }
    if dest.is_none() != (action == "estimate") {
        return Err(HELP.into());
    }
    let session = match ext.as_str() {
        "json" => read_scene(Path::new(input))?,
        "step" | "stp" | "iges" | "igs" => crate::cad::import(input, 0.05)?,
        _ => {
            let meshes = crate::reverse_input::for_print(input, &ext)?;
            return printing::run(
                &meshes.iter().collect::<Vec<_>>(),
                &settings,
                dest,
                action == "slice",
            );
        }
    };
    printing::run(&session.meshes(), &settings, dest, action == "slice")
}
