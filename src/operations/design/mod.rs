//! Bounded design workflows. Every trial starts from the same independent
//! source. Rebuild the winner and re-run the original gates before returning it.
mod checks;
mod product;
mod schema;
mod search;
mod selection;

use super::{variants, Fault};
use crate::{project::Snapshot, session::Session};
pub(super) use schema::descriptors;
use serde_json::{json, Value};

fn source(s: &Session, a: &Value) -> Result<Snapshot, Fault> {
    if a["groups"]
        .as_object()
        .is_some_and(|groups| groups.values().any(|v| !v.is_object()))
    {
        return Err("each group must be an object".into());
    }
    let model = Snapshot {
        scene: match a.get("scene") {
            Some(value) => serde_json::from_value(value.clone())?,
            None => s.scene(),
        },
        groups: serde_json::from_value(a.get("groups").cloned().unwrap_or(json!({})))?,
    };
    if model.scene.parts.is_empty() {
        return Err("provide a nonempty scene or load the source into this session".into());
    }
    crate::project::validate(&model)?;
    Ok(model)
}

pub(super) fn run(s: &Session, op: &str, a: Value) -> Result<Value, Fault> {
    match op {
        "select_engineering" => selection::select(a),
        "design_product" => product::design(s, a),
        "generate_alternatives" | "compare_prototypes" | "repair_until_valid" => {
            search::run(s, op, a)
        }
        "review_like_engineer" | "investigate_failure" => checks::review(s, op, a),
        _ => Err("unknown design operation".into()),
    }
}
