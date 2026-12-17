//! Read-only operations that guide guarded scene edits. The only way a
//! proposal reaches the live session is through the normal edit interface.
pub(super) mod checks;
mod context;
mod impact;
pub(super) mod intent;
mod repair;
mod select;

use super::{Fault, Session};
use serde_json::Value;

pub(super) fn descriptors() -> Vec<Value> {
    vec![
        context::descriptor(),
        select::descriptor(),
        impact::descriptor(),
        intent::descriptor(),
        repair::descriptor(),
    ]
}

pub(super) fn run(s: &Session, op: &str, args: Value) -> Result<Value, Fault> {
    match op {
        "scene_context" => context::run(s, args),
        "select_parts" => select::run(s, args),
        "change_impact" => impact::run(s, args),
        "review_intent" => intent::run(s, args),
        "repair_visual" => repair::run(s, args),
        _ => Err("unknown agent operation".into()),
    }
}

// Transaction roots and intent IDs come from the edit itself, never a
// caller-supplied substitute scene or list of affected parts.
pub(super) fn impact_options() -> Value {
    let mut fields = impact::descriptor()["inputSchema"]["properties"].take();
    if let Some(properties) = fields.as_object_mut() {
        properties.retain(|key, _| matches!(key.as_str(), "plans" | "links" | "artifacts"));
    }
    serde_json::json!({"type":"object","properties":fields,"additionalProperties":false,
        "description":"Report downstream dependencies of the actual changed parts using change_impact. Supply intents on the transaction."})
}
