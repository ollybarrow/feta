use super::{protocol, Fault, Session};
use serde_json::{Map, Value};

// Only a proposed workflow may omit required arguments. Each scheduled call
// goes through normal, complete validation again at execution time.
pub(super) fn validate_arguments(
    s: &Session,
    op: &str,
    args: Value,
    partial: bool,
) -> Result<Map<String, Value>, Fault> {
    let descriptor = protocol::descriptor(op).ok_or_else(|| Fault {
        code: "unknown_operation".into(),
        message: format!("unknown operation {op}. Use discover_tools to find a tool."),
        report: None,
    })?;
    let schema = &descriptor["inputSchema"];
    let Value::Object(mut fields) = args else {
        return Err("args must be an object".into());
    };
    for (field, value) in &fields {
        if schema["properties"].get(field).is_none() {
            return Err(format!("{op} does not accept {field:?}").into());
        }
        if value.is_null() {
            return Err(format!("argument {field:?} cannot be null").into());
        }
    }
    if let Some(revision) = fields.remove("ifRevision") {
        let expected: u64 = serde_json::from_value(revision)?;
        if expected != s.revision {
            return Err(Fault {
                code: "revision_conflict".into(),
                report: None,
                message: format!(
                    "expected revision {expected}; current revision is {}",
                    s.revision
                ),
            });
        }
    }
    for key in schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if !partial && !fields.contains_key(key) {
            return Err(format!("missing argument {key:?} for {op}").into());
        }
    }
    // Check primitive types before dispatch so malformed optional values
    // cannot silently fall back to a default. Tool implementations validate
    // nested structures, ranges, units and any cross-field constraints.
    for (name, value) in &fields {
        let property = &schema["properties"][name];
        let Some(kind) = property["type"].as_str() else {
            continue;
        };
        let valid = match kind {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "number" => value.is_number(),
            "integer" => value.is_i64() || value.is_u64(),
            "string" => value.is_string(),
            "boolean" => value.is_boolean(),
            _ => true,
        };
        if !valid {
            return Err(format!("{op} argument {name:?} expects {kind}").into());
        }
    }
    Ok(fields)
}
