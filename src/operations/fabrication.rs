//! Read-only access to manufacturing, component libraries and file inspection.
use super::{tool, Fault};
use crate::{electronics, manufacture, printing, protocol::MAX_INPUT, session::Session, wiring};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::Write;

pub(super) fn descriptors() -> Vec<Value> {
    vec![
        tool(
            "manufacture",
            "Check the active scene for mesh defects, thin walls and overhangs. Set repair to inspect a repaired copy and return its editable scene, before report and changes.",
            json!({
                "wallMm":{"type":"number","exclusiveMinimum":0,"default":0.8},
                "overhangDeg":{"type":"number","minimum":0,"maximum":90,"default":45},
                "repair":{"type":"boolean","default":false}
            }),
            &[],
        ),
        tool(
            "component_catalog",
            "List wiring connectors, electronics footprints or print presets and materials. Use query to filter names.",
            json!({
                "kind":{"type":"string","enum":["wiring","electronics","print"]},
                "query":{"type":"string","minLength":1,"description":"Case-insensitive substring of an entry name."}
            }),
            &["kind"],
        ),
        tool(
            "import_kicad",
            "Convert the contents of a supported .kicad_pcb board to a plan. Pass the plan to electronics for checks and geometry.",
            json!({"text":{"type":"string","minLength":1,"description":"KiCad board text with rectangular Edge.Cuts and two copper layers."}}),
            &["text"],
        ),
        tool(
            "inspect_print",
            "Inspect sliced G-code or SL1 data without executing commands. Reports print layers, material usage and applicable bed checks. Keep the entire encoded request under 8 MiB.",
            json!({
                "format":{"type":"string","enum":["gcode","sl1","sl1s"]},
                "dataBase64":{"type":"string","minLength":1},
                "settings":{"type":"object","description":"Same settings as print. Defaults to standard for G-code or resin for SL1."}
            }),
            &["format","dataBase64"],
        ),
    ]
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Screen {
    wall_mm: Option<f64>,
    overhang_deg: Option<f64>,
    #[serde(default)]
    repair: bool,
}

fn screen(s: &Session, args: Screen) -> Result<Value, Fault> {
    let wall = args.wall_mm.unwrap_or(0.8);
    let angle = args.overhang_deg.unwrap_or(45.);
    let before = manufacture::screen(s, wall, angle)?;
    if !args.repair {
        return Ok(before);
    }
    let (bytes, changes) = manufacture::repaired_copy(s)?;
    let mut copy = Session::default();
    copy.load(serde_json::from_slice(&bytes)?)?;
    let mut report = manufacture::screen(&copy, wall, angle)?;
    report["repair"] = json!({"changes":changes});
    report["before"] = before;
    report["scene"] = json!(copy.scene());
    Ok(report)
}

fn catalog(args: &Value) -> Result<Value, Fault> {
    let mut result = match args["kind"].as_str() {
        Some("wiring") => wiring::catalog(),
        Some("electronics") => electronics::catalog(),
        Some("print") => printing::profiles(),
        _ => return Err("kind must be wiring, electronics or print".into()),
    };
    let Some(query) = args.get("query") else {
        return Ok(result);
    };
    let query = query
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("query must be a nonempty name or substring")?
        .to_ascii_lowercase();
    let matches = |name: &str| name.to_ascii_lowercase().contains(&query);
    result.as_object_mut().unwrap().remove("example");
    for (list, field) in [
        ("footprints", "footprint"),
        ("connectors", "kind"),
        ("materials", "material"),
    ] {
        if let Some(entries) = result.get_mut(list).and_then(Value::as_array_mut) {
            entries.retain(|entry| entry[field].as_str().is_some_and(matches));
        }
    }
    if let Some(profiles) = result.get_mut("presets").and_then(Value::as_object_mut) {
        profiles.retain(|key, _| matches(key));
    }
    Ok(result)
}

fn inspect_print(mut args: Value) -> Result<Value, Fault> {
    let suffix = match args["format"].as_str() {
        Some("gcode") => ".gcode",
        Some("sl1" | "sl1s") => ".sl1",
        _ => return Err("format must be gcode, sl1 or sl1s".into()),
    };
    let mut settings = args
        .get_mut("settings")
        .map(Value::take)
        .unwrap_or_else(|| json!({}));
    if suffix == ".sl1" {
        settings
            .as_object_mut()
            .ok_or("settings must be an object")?
            .entry("preset")
            .or_insert(json!("resin"));
    }
    let profile = printing::Settings::resolve(settings)?;
    let encoded = args["dataBase64"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= MAX_INPUT)
        .ok_or("expected nonempty dataBase64 within the 8 MiB request limit")?;
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| "invalid base64 in dataBase64")?;
    let mut file = tempfile::Builder::new().suffix(suffix).tempfile()?;
    file.write_all(&bytes)?;
    printing::inspect(file.path(), &profile, None)
}

pub(super) fn run(s: &Session, op: &str, args: Value) -> Result<Value, Fault> {
    match op {
        "manufacture" => screen(s, serde_json::from_value(args)?),
        "component_catalog" => catalog(&args),
        "import_kicad" => {
            let board = args["text"]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() <= MAX_INPUT)
                .ok_or("expected KiCad board text within the 8 MiB request limit")?;
            Ok(json!({"plan":electronics::import(board.as_bytes())?}))
        }
        "inspect_print" => inspect_print(args),
        _ => Err("unknown fabrication operation".into()),
    }
}
