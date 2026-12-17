//! Attach a reason to each design check. A handoff stores these declarations,
//! never a cached verdict or a command to execute at resume time.
mod review;
use super::checks;
use crate::{
    model::valid_name,
    operations::{intelligence::text, tool, Fault},
    session::Session,
};
use serde_json::{json, Value};
use std::collections::HashSet;

pub(in crate::operations) fn schema() -> Value {
    let mut specs = checks::schema();
    let item = &mut specs["items"];
    item["required"] = json!(["id", "why"]);
    item["properties"]["why"] = json!({"type":"string","minLength":1,"maxLength":512,
        "description":"Why this requirement must hold across revisions."});
    item["properties"]["parts"] = json!({"type":"array","uniqueItems":true,
        "items":{"type":"string","minLength":1,"maxLength":128},"maxItems":512,
        "description":"Part names that must still exist. Scope measurements separately in args."});
    item["dependentRequired"] = json!({"tool":["args"],"args":["tool"]});
    specs["description"] = json!("Requirements with stable IDs and reasons. Supply tool and args together. Omit both for manual review. Manual items cannot guard a transaction.");
    specs
}

pub(super) fn descriptor() -> Value {
    let mut spec = tool("review_intent",
        "Check design intent across revisions, including regressions, missing parts and requirements for manual review. Repeats the same checks on an optional baseline scene.",
        json!({
            "intents":schema(),
            "scene":{"type":"object","description":"Optional candidate scene instead of the active scene."},
            "baseline":{"type":"object","description":"Earlier scene, for example a snapshot from resume_project."}
        }), &["intents"]);
    spec["inputSchema"]["examples"] = json!([{
        "scene":{"version":1,"name":"Guide","unit":"mm","parts":[
            {"name":"rail","shape":{"type":"box","size":[100,10,60]}}
        ]},
        "intents":[{"id":"envelope","why":"Match the stock fixture","parts":["rail"],
            "tool":"check_scale","args":{"part":"rail","unit":"mm","expectedSize":[100,10,60],"tolerance":0.05}}]
    }]);
    spec
}

fn compile(items: &[Value], manual: bool) -> Result<Value, Fault> {
    if !(1..=16).contains(&items.len()) {
        return Err("provide 1 to 16 intents".into());
    }
    let mut ids = HashSet::new();
    let mut checks = Vec::new();
    for item in items {
        let fields = item.as_object().ok_or("each intent must be an object")?;
        if fields
            .keys()
            .any(|k| !matches!(k.as_str(), "id" | "why" | "parts" | "tool" | "args"))
        {
            return Err("intent fields are id, why, parts, tool and args".into());
        }
        let id = item["id"].as_str().ok_or("each intent needs a string id")?;
        if !valid_name(id) || !ids.insert(id) {
            return Err("intent IDs must be distinct names up to 128 bytes".into());
        }
        text(item["why"].as_str().unwrap_or(""), "intent why", 512)?;
        if let Some(parts) = fields.get("parts") {
            let names = parts.as_array().ok_or("intent parts must be an array")?;
            let mut seen = HashSet::new();
            if names.len() > crate::session::MAX_PARTS
                || names.iter().any(|n| {
                    !n.as_str()
                        .is_some_and(|name| valid_name(name) && seen.insert(name))
                })
            {
                return Err("use up to 512 distinct valid part names per intent".into());
            }
        }
        match (fields.get("tool"), fields.get("args")) {
            (None, None) if manual => (),
            (None, None) => {
                return Err(
                    format!("intent {id:?} requires manual review and cannot guard edits").into(),
                )
            }
            (Some(tool), Some(args)) if tool.is_string() && args.is_object() => {
                checks.push(json!({"id":id,"tool":tool,"args":args}));
            }
            _ => {
                return Err(
                    "supply both intent tool and args, or omit both for manual review".into(),
                )
            }
        }
    }
    if checks.is_empty() {
        return Ok(Value::Array(checks));
    }
    let checks = Value::Array(checks);
    checks::validate(&checks)?;
    Ok(checks)
}

pub(in crate::operations) fn validate(items: &[Value]) -> Result<(), Fault> {
    if !items.is_empty() {
        compile(items, true)?;
    }
    Ok(())
}

pub(in crate::operations) fn guards(intents: &Value) -> Result<Value, Fault> {
    compile(intents.as_array().ok_or("intents must be an array")?, false)
}

fn missing<'a>(s: &Session, item: &'a Value) -> Vec<&'a str> {
    item["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|name| s.part(name).is_none())
        .collect()
}

pub(in crate::operations) fn require_parts(s: &Session, intents: &Value) -> Result<(), Fault> {
    for item in intents.as_array().ok_or("intents must be an array")? {
        let missing = missing(s, item);
        if !missing.is_empty() {
            return Err(Fault {
                code: "missing_intent_parts".into(),
                message: format!("intent {} requires missing parts {missing:?}", item["id"]),
                report: Some(json!({"id":item["id"],"missingParts":missing})),
            });
        }
    }
    Ok(())
}

pub(super) fn run(s: &Session, args: Value) -> Result<Value, Fault> {
    review::run(s, args)
}
