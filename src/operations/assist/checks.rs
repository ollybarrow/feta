//! A closed list of in-memory measurements. Never interpret a workflow or
//! dispatch arbitrary calls supplied by a proposal or saved project.
use crate::{
    operations::{self, catalog, plans, Fault},
    session::Session,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

const TOOLS: &[&str] = &[
    "visual_review",
    "inspect_views",
    "verify_requirements",
    "review_design",
    "check_scale",
    "manufacture",
    "detect_interference",
    "validate_tolerances",
    "simulate_motion",
    "simulate_load",
];

pub(in crate::operations) fn schema() -> Value {
    json!({"type":"array","minItems":1,"maxItems":16,
        "description":"Fixed acceptance checks on the candidate only. Use distinct IDs. No output files, repairs, scene overrides or images.",
        "items":{"type":"object","required":["id","tool","args"],"additionalProperties":false,
        "properties":{
            "id":{"type":"string","minLength":1,"maxLength":128},
            "tool":{"type":"string","enum":TOOLS},
            "args":{"type":"object","description":"Arguments of this check. check_scale requires expectedSize."}
        }}
    })
}

pub(in crate::operations) fn validate(checks: &Value) -> Result<(), Fault> {
    let rows = checks
        .as_array()
        .filter(|a| (1..=16).contains(&a.len()))
        .ok_or("provide 1 to 16 checks and executable intents combined")?;
    let mut seen = BTreeSet::new();
    for row in rows {
        let id = row["id"]
            .as_str()
            .filter(|s| !s.trim().is_empty() && s.len() <= 128)
            .ok_or("check id must be a nonblank string of at most 128 bytes")?;
        if !seen.insert(id) {
            return Err(format!("duplicate check id {id:?}").into());
        }
        let tool = row["tool"]
            .as_str()
            .filter(|s| TOOLS.contains(s))
            .ok_or_else(|| format!("unsupported check tool for {id:?}"))?;
        if row.get("args").is_none() || row.as_object().is_none_or(|v| v.len() != 3) {
            return Err("each check accepts only id, tool and args".into());
        }
        let args = &row["args"];
        for key in ["scene", "ifRevision", "dir", "path"] {
            if args.get(key).is_some() {
                return Err(format!("check {id:?} cannot set {key}").into());
            }
        }
        for key in [
            "images",
            "annotate",
            "autoCorrect",
            "includeModel",
            "repair",
        ] {
            if args.get(key).is_some_and(|v| v != false) {
                return Err(format!("check {id:?} cannot enable {key}").into());
            }
        }
        operations::validate(&Session::default(), tool, args.clone())?;
        if tool == "check_scale" && args.get("expectedSize").is_none() {
            return Err("a check_scale guard requires expectedSize".into());
        }
        if tool == "detect_interference" && args["parts"].as_array().is_some_and(|v| v.len() < 2) {
            return Err("select at least two parts for a clearance check".into());
        }
    }
    Ok(())
}

fn measure(s: &Session, tool: &str, mut args: Map<String, Value>) -> Result<Value, Fault> {
    match tool {
        "validate_tolerances" => crate::engineering::run(
            s,
            "tolerance",
            args.remove("plan").ok_or("missing plan")?,
            None,
            false,
        ),
        "simulate_motion" => {
            args.remove("includeModel");
            plans::simulate(s, args, false)
        }
        _ => {
            if tool == "visual_review" {
                args.insert("images".into(), json!(false));
                args.entry("compact").or_insert(json!(true));
            }
            catalog::run(s, tool, Value::Object(args))
        }
    }
}

// Distinguish the outcome of a successful measurement from a passing design.
pub(in crate::operations) fn verdict(tool: &str, result: &mut Value) -> bool {
    match tool {
        "detect_interference" => {
            if !result["surfaceOnly"].as_array().is_some_and(Vec::is_empty) {
                result["warning"] = json!("Solid clearance requires closed, consistently oriented parts. Inspect surfaceOnly.");
                return false;
            }
            result["count"] == 0
        }
        "simulate_motion" => result["report"]["pass"] == true,
        _ => result["pass"] == true,
    }
}

pub(in crate::operations) fn evaluate(s: &Session, checks: &Value) -> Result<Vec<Value>, Fault> {
    validate(checks)?;
    let rows = checks.as_array().unwrap();
    let mut reports = Vec::with_capacity(rows.len());
    for check in rows {
        let tool = check["tool"].as_str().unwrap();
        let args = check["args"].as_object().unwrap().clone();
        let mut row = json!({"id":check["id"],"tool":tool,"pass":false});
        match measure(s, tool, args) {
            Ok(mut result) => {
                row["pass"] = json!(verdict(tool, &mut result));
                // Never label a candidate with a current or future live revision.
                if let Some(fields) = result.as_object_mut() {
                    fields.remove("revision");
                }
                row["result"] = result;
            }
            Err(error) => row["error"] = json!(error),
        }
        reports.push(row);
    }
    Ok(reports)
}
