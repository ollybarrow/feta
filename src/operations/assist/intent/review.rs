//! Compare measurements by replaying the same rules against both scenes.
use super::{checks, compile, missing, Fault, Session};
use crate::model::Scene;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    intents: Vec<Value>,
    baseline: Option<Scene>,
    scene: Option<Scene>,
}

fn load(scene: Scene) -> Result<Session, Fault> {
    let mut copy = Session::default();
    copy.load(scene)?;
    Ok(copy)
}

fn measure(s: &Session, items: &[Value], rules: &Value) -> Result<Vec<Value>, Fault> {
    let mut evidence = if rules.as_array().is_some_and(Vec::is_empty) {
        Vec::new()
    } else {
        checks::evaluate(s, rules)?
    };
    Ok(items
        .iter()
        .map(|item| {
            let absent = missing(s, item);
            let mut record = json!({"pass":null,"missingParts":absent});
            if !absent.is_empty() {
                record["pass"] = json!(false);
            }
            if let Some(rule) = evidence.iter_mut().find(|r| r["id"] == item["id"]) {
                if let Some(error) = rule.get_mut("error") {
                    record["error"] = error.take();
                } else {
                    if absent.is_empty() {
                        record["pass"] = rule["pass"].clone();
                    }
                    record["result"] = rule["result"].take();
                }
            }
            record["status"] = json!(match record["pass"].as_bool() {
                Some(true) => "passed",
                Some(false) => "failed",
                None => "unverified",
            });
            record
        })
        .collect())
}

pub(super) fn run(active: &Session, args: Value) -> Result<Value, Fault> {
    let req: Request = serde_json::from_value(args)?;
    let rules = compile(&req.intents, true)?;
    let supplied = req.scene.map(load).transpose()?;
    let current = supplied.as_ref().unwrap_or(active);
    let mut records = measure(current, &req.intents, &rules)?;
    if let Some(baseline) = req.baseline {
        let previous = measure(&load(baseline)?, &req.intents, &rules)?;
        for (now, old) in records.iter_mut().zip(previous) {
            match (old["pass"].as_bool(), now["pass"].as_bool()) {
                (Some(true), Some(false)) => now["status"] = json!("regressed"),
                (Some(false), Some(true)) => now["status"] = json!("resolved"),
                _ => (),
            }
            now["baseline"] = old;
        }
    }
    let mut summary = json!({"passed":0,"failed":0,"regressed":0,"resolved":0,"unverified":0});
    for (item, record) in req.intents.iter().zip(&mut records) {
        for field in ["id", "parts", "why", "tool"] {
            if let Some(value) = item.get(field) {
                record[field] = value.clone();
            }
        }
        let status = record["status"].as_str().unwrap();
        summary[status] = json!(summary[status].as_u64().unwrap() + 1);
    }
    Ok(json!({
        "pass":records.iter().all(|r|r["pass"]==true),
        "reviewedRevision":supplied.is_none().then_some(active.revision),
        "intents":records,"summary":summary
    }))
}
