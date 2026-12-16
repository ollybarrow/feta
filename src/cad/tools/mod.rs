//! CAD documents use millimetres and travel explicitly between tool calls.
//! No resolved geometry replaces the editable formulas or the native scene.
mod exchange;
mod schema;

pub(crate) use schema::descriptors;

use super::{Fault, History, Options, Session};
use serde_json::{json, Value};

fn take_design(args: &mut Value) -> Result<Value, Fault> {
    args.get_mut("design")
        .filter(|v| v.is_object())
        .map(Value::take)
        .ok_or_else(|| "supply the editable design object from a previous CAD call".into())
}

fn append(op: &str, mut args: Value) -> Result<Value, Fault> {
    let mut design = if op == "create_sketch" && args.get("design").is_none() {
        let mut draft = json!({"version":1,"name":"Draft","units":"mm","features":[]});
        for key in ["name", "parameters"] {
            if let Some(value) = args.get_mut(key) {
                draft[key] = value.take();
            }
        }
        draft
    } else {
        if args.get("name").is_some() || args.get("parameters").is_some() {
            return Err("name and parameters only start a new design. Use edit_feature to change existing parameters".into());
        }
        take_design(&mut args)?
    };
    let mut feature = args
        .get_mut("feature")
        .filter(|v| v.is_object())
        .map(Value::take)
        .ok_or("expected a feature object")?;
    let kind = match op {
        "create_sketch" => "sketch",
        "shell" => "hollow",
        "pattern" => match feature["op"].as_str() {
            Some("linear_pattern" | "circular_pattern") => "pattern",
            _ => {
                return Err("pattern requires feature.op linear_pattern or circular_pattern".into())
            }
        },
        _ => op,
    };
    if kind != "pattern" {
        if feature.get("op").is_some_and(|v| v != kind) {
            return Err(format!("{op} expects a {kind} feature").into());
        }
        feature["op"] = json!(kind);
    }
    if let Some(ids) = args.get_mut("outputs") {
        design["outputs"] = ids.take();
    }
    design["features"]
        .as_array_mut()
        .ok_or("design requires a features array")?
        .push(feature);
    let mut history = History::new(design, Options::default())?;
    let mut result = edited(&history)?;
    result["feature"] = history.report["features"]
        .as_array_mut()
        .unwrap()
        .pop()
        .unwrap();
    Ok(result)
}

fn edited(history: &History) -> Result<Value, Fault> {
    let document: Value = serde_json::from_slice(&history.document()?)?;
    Ok(json!({"design":document,"outputs":history.report["outputs"]}))
}

pub(crate) fn run(s: &Session, op: &str, mut args: Value) -> Result<Value, Fault> {
    match op {
        "create_sketch" | "extrude" | "revolve" | "sweep" | "loft" | "shell" | "pattern" => {
            append(op, args)
        }
        "cad_import" => exchange::import(args),
        "cad_build" => exchange::build(s, args),
        "cad_rebuild" | "run_engineering_loop" => exchange::bundle(op, args),
        "cad_history" | "solve_sketch" | "edit_feature" | "rollback" => {
            let design = take_design(&mut args)?;
            let mut history =
                History::new(design, Options::from_args(&args, op == "edit_feature")?)?;
            match op {
                "cad_history" => Ok(history.report),
                "solve_sketch" => {
                    let id = args.get("id");
                    let mut sketches = history.report["features"].take();
                    let rows = sketches.as_array_mut().unwrap();
                    rows.retain(|r| r["op"] == "sketch" && id.is_none_or(|name| name == &r["id"]));
                    if rows.is_empty() {
                        return Err("no matching sketch in this design".into());
                    }
                    Ok(
                        json!({"units":"mm","sketches":sketches,"parameters":history.report["parameters"]}),
                    )
                }
                _ => edited(&history),
            }
        }
        _ => Err("unknown CAD tool".into()),
    }
}
