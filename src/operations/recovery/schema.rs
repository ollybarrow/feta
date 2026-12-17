use super::{protocol, schema_call, Value};
use serde_json::json;

// Match diagnostics against the registered schema. Only known field names and
// schema metadata enter the suggestion, never arbitrary caller values.
pub(super) fn explain(op: &str, msg: &str, code: &str) -> Value {
    let Some(tool) = protocol::descriptor(op) else {
        return super::unknown(op);
    };
    let schema = &tool["inputSchema"];
    let mut res = schema_call(
        op,
        code,
        "Check the input schema, including required fields, units and bounds, before retrying.",
    );
    let Some(properties) = schema["properties"].as_object() else {
        return res;
    };
    if let Some(bad) = msg
        .strip_prefix(&format!("{op} does not accept "))
        .filter(|s| s.len() <= 130)
        .and_then(|s| serde_json::from_str::<String>(s).ok())
    {
        res["kind"] = json!("invalid_argument");
        if let Some(name) = super::corrections::unique(&bad, properties.keys().map(String::as_str))
        {
            res["suggestedArgument"] = json!(name);
        }
        return res;
    }
    for (name, field) in properties {
        let missing = msg == format!("missing argument {name:?} for {op}");
        let invalid = msg.starts_with(&format!("{op} argument {name:?} expects "))
            || msg == format!("argument {name:?} cannot be null");
        if missing || invalid {
            res["kind"] = json!(if missing {
                "missing_argument"
            } else {
                "invalid_argument"
            });
            res["argument"] = json!(name);
            if let Some(kind) = field.get("type") {
                res["expectedType"] = kind.clone();
            }
            break;
        }
    }
    res
}
