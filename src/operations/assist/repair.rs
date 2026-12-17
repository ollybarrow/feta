//! Search on a private scene. Replaying a passing edit is always an explicit
//! transaction on the source revision, guarded by the same acceptance checks.
mod constraints;
mod motion;
mod schema;
use crate::{model::Scene, operations::Fault, session::Session};
use constraints::Constraints;
use motion::Move;
pub(super) use schema::descriptor;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    scene: Option<Scene>,
    visual: Value,
    #[serde(rename = "move")]
    motion: Option<Move>,
    #[serde(default)]
    checks: Vec<Value>,
    intents: Option<Value>,
    budget: Option<usize>,
}

fn failed(rows: &[Value]) -> Vec<&Value> {
    rows.iter()
        .filter(|r| r["pass"] != true)
        .map(|r| &r["id"])
        .collect()
}

fn evidence(rows: &[Value]) -> Value {
    let review = &rows[0]["result"];
    let parts: Vec<_> = review["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["required"] == true)
        .map(|p| {
            json!({"name":p["name"],"visiblePixels":p["visiblePixels"],
            "projectedPixels":p["projectedPixels"],"visibleFraction":p["visibleFraction"],
            "blockers":p["blockers"],"blockerCount":p["blockerCount"]})
        })
        .collect();
    let issues: Vec<_> = review["issues"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["severity"] == "error")
        .take(16)
        .collect();
    let errors: Vec<_> = rows
        .iter()
        .filter(|r| r.get("error").is_some())
        .map(|r| json!({"id":r["id"],"message":r["error"]["message"]}))
        .collect();
    json!({"visualPass":rows[0]["pass"],"parts":parts,"issues":issues,
        "failedChecks":failed(rows),"errors":errors})
}

pub(super) fn run(active: &Session, args: Value) -> Result<Value, Fault> {
    let mut req: Request = serde_json::from_value(args)?;
    let budget = req.budget.unwrap_or(12);
    if !(1..=32).contains(&budget) {
        return Err("repair budget must be 1 to 32".into());
    }
    let mut supplied = Session::default();
    let inline = req.scene.is_some();
    let source = if let Some(scene) = req.scene.take() {
        supplied.load(scene)?;
        &supplied
    } else {
        active
    };
    if let Some(motion) = &req.motion {
        motion.validate(source)?;
    }
    let mut checks = Constraints::new(source, &mut req)?;
    let original = checks.evaluate(source)?;
    let frame = checks.lock_frame(&original[0])?;
    let mut report = json!({"before":evidence(&original),"frame":frame,"budget":budget,
        "pass":false,"attempts":0,"inline":inline});
    if failed(&original).is_empty() {
        report["pass"] = json!(true);
        report["status"] = json!("already_valid");
        return Ok(report);
    }
    let review = &original[0]["result"];
    let blocked = review["issues"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|issue| issue["severity"] == "error" && issue["primaryBlocker"].is_object());
    if !blocked {
        report["status"] = json!("no_occlusion");
        report["guidance"] =
            json!("Inspect failed checks. This search repairs occluded required parts only.");
        return Ok(report);
    }
    let Some(motion) = req.motion else {
        report["status"] = json!("needs_permission");
        report["guidance"]=json!("Supply move with the permitted part, axis, signed travel limits and step in millimetres.");
        return Ok(report);
    };
    let offsets = motion.offsets(review, budget)?;
    if offsets.is_empty() {
        report["status"] = json!("unrelated_part");
        report["guidance"] = json!(
            "Review the required parts and their visible blockers before choosing a movable part."
        );
        return Ok(report);
    }
    let mut trial = Session::default();
    trial.load(source.scene())?;
    let mut log = Vec::new();
    for offset in offsets {
        // Every candidate is absolute, including mesh vertices. Trials
        // cannot accumulate displacement beyond the authorised stroke.
        let changes = motion.patch(source, offset)?;
        if let Err(error) = trial.edit(&motion.part, changes.clone()) {
            log.push(json!({"offsetMm":offset,"error":error}));
            continue;
        }
        let checked = checks.evaluate(&trial)?;
        let failures = failed(&checked);
        log.push(json!({"offsetMm":offset,"failedChecks":failures}));
        if failures.is_empty() {
            report["pass"] = json!(true);
            report["status"] = json!("proposed");
            report["after"] = evidence(&checked);
            report["offsetMm"] = json!(offset);
            let step = json!({"op":"edit","args":{"name":motion.part,"changes":changes}});
            if inline {
                report["proposal"] = step;
                report["guidance"]=json!("Load the matching scene and rerun without scene to obtain a guarded transaction.");
            } else {
                report["transaction"] = checks.transaction(active.revision, step)?;
            }
            break;
        }
    }
    if report["pass"] == false {
        report["status"] = json!("search_exhausted");
        report["guidance"] = json!(
            "No sampled translation passed every check. Review failed checks and permitted travel."
        );
    }
    report["attempts"] = json!(log.len());
    report["trials"] = Value::Array(log);
    Ok(report)
}
