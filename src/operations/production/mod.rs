//! Read-only process estimates and design review, plus an explicit ZIP export.
mod package;
mod plates;
mod processes;
mod screen;

use super::{tool, Fault};
use crate::session::Session;
use serde_json::{json, Value};

fn number(min: f64, max: f64) -> Value {
    json!({"type":"number","minimum":min,"maximum":max})
}

fn count(max: u32) -> Value {
    json!({"type":"integer","minimum":1,"maximum":max})
}

fn dimension() -> Value {
    number(0.0001, 1e6)
}

fn spec(name: &str, desc: &str, fields: Value, example: Value) -> Value {
    let required: Vec<_> = fields
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut descriptor = tool(name, desc, fields.clone(), &required);
    descriptor["inputSchema"]["examples"] = json!([example]);
    descriptor
}

pub(super) fn descriptors() -> Vec<Value> {
    let mut tools = processes::descriptors();
    let scene = json!({"name":"Panel","version":1,"parts":[
        {"name":"plate","shape":{"type":"box","size":[0.08,0.002,0.04]}}
    ]});
    let common = json!({
        "scene":{"type":"object","required":["name","parts","version"],"description":"Editable scene in metres. Defaults to the session."},
        "process":{"type":"string","enum":["fdm","cnc","sheet_metal","laser","injection_moulding"],"default":"fdm"},
        "minWallMm":{"type":"number","minimum":0.001,"maximum":1000,"default":0.8},
        "overhangDeg":{"type":"number","minimum":0,"maximum":90,"description":"FDM only, degrees from vertical. Defaults to 45."},
        "minDraftDeg":{"type":"number","minimum":0,"maximum":45,"description":"Injection moulding only, minimum taper from vertical. Defaults to 1."},
        "stockThicknessMm":{"type":"number","minimum":0.001,"maximum":1000,"description":"Optional Y gauge for laser and sheet metal blanks."},
        "maxBlankMm":{"type":"array","minItems":3,"maxItems":3,"items":dimension(),"description":"Optional maximum XYZ envelope of each individual part."}
    });
    let mut optimise = common.clone();
    optimise["maxChangeMm"] = json!({"type":"number","minimum":0,"maximum":1000,"default":2,"description":"Upper bound on changes to any box span, including the top of a drafted box."});
    optimise["lockedParts"] =
        json!({"type":"array","uniqueItems":true,"maxItems":512,"items":{"type":"string"}});
    let mut edit=tool("optimise_for_manufacturing",
        "Screen a Y-up scene and propose bounded edits to box walls, sheet gauge or mould draft. Returns an editable scene without changing the session. Review all fit and tolerance effects.",
        optimise,&[]);
    edit["inputSchema"]["examples"] =
        json!([{"scene":scene,"process":"sheet_metal","stockThicknessMm":2.5}]);
    tools.push(edit);

    let mut prepare = common;
    prepare["path"] = json!({"type":"string","minLength":1,"description":"Optional new ZIP file in an existing directory. Omit for inline bytes."});
    prepare["quantity"] = count(1_000_000);
    prepare["quantity"]["default"] = json!(1);
    prepare["material"] = json!({"type":"string","minLength":1,"maxLength":128,"description":"Optional physical stock label for the whole BOM. Render materials do not specify engineering stock."});
    prepare["densityGcm3"] = number(0.0001, 50.);
    prepare["pricePerKg"] = number(0., 1e9);
    let mut package=tool("prepare_production",
        "Package a manufacturing review as a ZIP with an editable model, dimensioned sheets, geometry exports, checks and BOM. Check pass before use. A passing screen still needs engineering approval.",
        prepare,&[]);
    package["inputSchema"]["examples"] = json!([{"scene":scene,"process":"laser","stockThicknessMm":2.,"material":"Aluminium","quantity":4,"densityGcm3":2.7,"pricePerKg":4.}]);
    tools.push(package);
    tools.push(plates::descriptor());
    tools
}

// Use the declared bounds for both top-level numbers and nested arrays.
// Names, required fields and top-level types are checked by operations::run.
fn bounds(key: &str, input: &Value, schema: &Value) -> Result<(), Fault> {
    match schema["type"].as_str() {
        Some("number" | "integer") => {
            let (min, max) = (
                schema["minimum"].as_f64().unwrap(),
                schema["maximum"].as_f64().unwrap(),
            );
            if !input.as_f64().is_some_and(|v| (min..=max).contains(&v)) {
                return Err(format!("{key} must be a number from {min} to {max}").into());
            }
        }
        Some("array") => {
            let rows = input
                .as_array()
                .ok_or_else(|| format!("{key} expects an array"))?;
            let min = schema["minItems"].as_u64().unwrap_or(0) as usize;
            let max = schema["maxItems"].as_u64().unwrap() as usize;
            if !(min..=max).contains(&rows.len()) {
                return Err(format!("{key} expects {min}..={max} items").into());
            }
            for row in rows {
                bounds(key, row, &schema["items"])?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn run(s: &Session, op: &str, mut args: Value) -> Result<Value, Fault> {
    let descriptor = crate::protocol::descriptor(op).ok_or("unknown production tool")?;
    let props = &descriptor["inputSchema"]["properties"];
    for (key, v) in args.as_object().unwrap() {
        bounds(key, v, &props[key])?;
    }
    match op {
        "optimise_for_manufacturing" | "prepare_production" | "print_plates" => {
            let mut supplied = Session::default();
            let input = if let Some(scene) = args.get_mut("scene") {
                supplied.load(serde_json::from_value(scene.take())?)?;
                &supplied
            } else {
                s
            };
            if op == "print_plates" {
                return plates::build(input, &args);
            }
            let rules = screen::Rules::new(&args)?;
            if op == "prepare_production" {
                package::build(input, &rules, &args)
            } else {
                screen::optimise(input, &rules, &args)
            }
        }
        _ => processes::calculate(op, &args),
    }
}
