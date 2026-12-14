use crate::{project::Snapshot, semantic};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Dimension<'a> {
    part: &'a str,
    path: &'a str,
    value: serde_json::Number,
}

fn array<'a>(plan: &'a Value, field: &str) -> Result<&'a [Value], String> {
    match plan.get(field) {
        None => Ok(&[]),
        Some(Value::Array(items)) => Ok(items),
        _ => Err(format!("{field} must be an array")),
    }
}

/// Apply dimensions, semantic edits and constraints in one lock-protected batch.
/// Call project::validate on the returned snapshot before publishing it.
pub fn apply(source: &Snapshot, resolved: &Value) -> Result<Snapshot, String> {
    if !resolved.is_object() || resolved.get("parameters").is_some() {
        return Err("expected a resolved plan object".into());
    }
    let parts: BTreeMap<_, _> = source
        .scene
        .parts
        .iter()
        .map(|p| (p.name.as_str(), p))
        .collect();
    let mut changed = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for (i, item) in array(resolved, "dimensions")?.iter().enumerate() {
        if !item.is_object() {
            return Err(format!("dimension {} must be an object", i + 1));
        }
        let Dimension { part, path, value } =
            Dimension::deserialize(item).map_err(|e| format!("dimension {}: {e}", i + 1))?;
        let original = parts
            .get(part)
            .ok_or_else(|| format!("unknown part {part:?}"))?;
        if !seen.insert((part, path)) {
            return Err(format!("duplicate dimension {part:?} {path:?}"));
        }
        let target = changed.entry(part).or_insert_with(|| json!(original));
        let field = target
            .pointer_mut(path)
            .filter(|v| v.is_number())
            .ok_or_else(|| format!("expected an existing numeric field at {part:?} {path:?}"))?;
        // Plan arithmetic uses f64. A count still needs the integer JSON
        // representation required by the native shape decoder.
        *field = if field.is_u64() && path.ends_with("/count") {
            let n = value
                .as_f64()
                .filter(|n| n.fract() == 0. && (1.0..=256.).contains(n))
                .ok_or("pattern count must be an integer from 1 to 256")?;
            json!(n as u64)
        } else {
            Value::Number(value)
        };
    }
    let mut ops: Vec<_> = changed
        .into_values()
        .map(|part| json!({"op":"put","part":part}))
        .collect();
    ops.extend_from_slice(array(resolved, "edits")?);
    let constraints = array(resolved, "constraints")?;
    let (mut next, locked) = semantic::apply_with_locks(source, &ops)?;
    if !constraints.is_empty() {
        super::constraints::solve(&mut next, &locked, constraints)?;
    }
    Ok(next)
}
