mod catalog;
mod components;
mod construction;
mod coordination;
mod delivery;
mod design;
mod disassembly;
pub use disassembly::run_cli as disassemble_cli;
mod electrical;
mod fabrication;
mod feedback;
mod files;
mod history;
mod intelligence;
mod mechanical;
mod modelling;
mod part_library;
mod physics;
mod plans;
mod print_design;
mod production;
mod profiles;
mod project_memory;
mod render;
mod reverse;
mod spatial;
mod structural;
mod units;
mod variants;
mod vision;
mod workflows;
mod workspace;
pub(crate) use catalog::is_read_only;
pub use files::{
    atomic_write, batch, export, export_standard, output_directory, read_scene, save_preview,
    save_preview_with_options, write_new, MAX_SCENE_BYTES,
};
pub use render::Preview;
pub use workflows::register_cli;
pub(crate) use workspace::Journal;

use crate::{model, protocol, session::Session};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Map, Value};

pub(crate) fn extra_descriptors() -> Vec<Value> {
    let mut descriptors = catalog::descriptors();
    descriptors.extend(workspace::descriptors());
    descriptors
}

#[derive(Debug, Serialize)]
pub struct Fault {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<Value>,
}
impl From<String> for Fault {
    fn from(message: String) -> Self {
        Self {
            code: "invalid_request".into(),
            message,
            report: None,
        }
    }
}
impl From<&str> for Fault {
    fn from(s: &str) -> Self {
        Self::from(s.to_owned())
    }
}
impl From<std::io::Error> for Fault {
    fn from(e: std::io::Error) -> Self {
        Self {
            code: "file_error".into(),
            message: e.to_string(),
            report: None,
        }
    }
}
impl From<serde_json::Error> for Fault {
    fn from(e: serde_json::Error) -> Self {
        Self::from(e.to_string())
    }
}

fn required<T: DeserializeOwned>(fields: &mut Map<String, Value>, key: &str) -> Result<T, Fault> {
    let value = fields
        .remove(key)
        .ok_or_else(|| format!("missing argument {key:?}"))?;
    Ok(serde_json::from_value(value)?)
}

pub fn run(s: &mut Session, op: &str, args: Value) -> Result<Value, Fault> {
    let fields = validate(s, op, args)?;
    if matches!(op, "load" | "put" | "edit" | "remove" | "transaction")
        || (op == "history" && fields.get("action").is_some_and(|v| v == "checkout"))
    {
        return workspace::record(s, |s| dispatch(s, op, fields));
    }
    dispatch(s, op, fields)
}

fn validate(s: &Session, op: &str, args: Value) -> Result<Map<String, Value>, Fault> {
    validate_arguments(s, op, args, false)
}

// Only a proposed workflow may omit required arguments. Each scheduled call
// goes through normal, complete validation again at execution time.
fn validate_arguments(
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

fn dispatch(s: &mut Session, op: &str, mut fields: Map<String, Value>) -> Result<Value, Fault> {
    Ok(match op {
        "transaction" | "undo" | "redo" => workspace::run(s, op, fields)?,
        "simulate_motion" => {
            let include: bool = fields
                .remove("includeModel")
                .map(serde_json::from_value)
                .transpose()?
                .unwrap_or(false);
            plans::simulate(s, fields, include)?
        }
        "validate_tolerances" => {
            let mut result = crate::engineering::run(
                s,
                "tolerance",
                required(&mut fields, "plan")?,
                None,
                false,
            )?;
            result["revision"] = json!(s.revision);
            result
        }
        "schema" => protocol::schema(),
        "check_update" => crate::updates::check(),
        "assembly" | "electronics" | "tolerance" | "wiring" => {
            let dir: Option<String> = fields
                .remove("dir")
                .map(serde_json::from_value)
                .transpose()?;
            let plan = required(&mut fields, "plan")?;
            let path = dir.as_deref().map(std::path::Path::new);
            let mut result = if op == "wiring" {
                crate::wiring::run(s, plan, path, true)?
            } else {
                crate::engineering::run(s, op, plan, path, true)?
            };
            result["revision"] = json!(s.revision);
            result
        }
        "print" => {
            let dir = fields
                .remove("dir")
                .map(serde_json::from_value)
                .transpose()?;
            let settings = fields.remove("settings").unwrap_or_else(|| json!({}));
            crate::printing::session(s, settings, dir)?
        }
        "reverse" => reverse::run(s, fields)?,
        "understand" => plans::understand(s, fields)?,
        "parametric" | "animate" => plans::run(s, op, fields)?,
        "history" => history::run(s, fields)?,
        "load" => {
            s.load(required(&mut fields, "scene")?)?;
            s.summary()
        }
        "put" => {
            let stats = s.put(required(&mut fields, "part")?)?;
            json!({"revision":s.revision,"mesh":stats})
        }
        "edit" => {
            let name: String = required(&mut fields, "name")?;
            let stats = s.edit(&name, required(&mut fields, "changes")?)?;
            json!({"revision":s.revision,"mesh":stats})
        }
        "remove" => {
            s.remove(&required::<String>(&mut fields, "name")?)?;
            s.summary()
        }
        "inspect" => {
            let name: Option<String> = fields
                .remove("name")
                .map(serde_json::from_value)
                .transpose()?;
            if name.as_deref().is_some_and(|n| !model::valid_name(n)) {
                return Err("invalid part name".into());
            }
            s.inspect(name.as_deref())?
        }
        "preview" => render::run(s, fields)?,
        "batch" => files::batch(
            s,
            &required::<Vec<String>>(&mut fields, "formats")?,
            &required::<String>(&mut fields, "dir")?,
        )?,
        "export" => {
            let standard = fields
                .remove("standard")
                .map(serde_json::from_value)
                .transpose()?;
            match (fields.get("path"), fields.get("format")) {
                (Some(path), None) => files::save(
                    s,
                    path.as_str().ok_or("export path must be a string")?,
                    standard,
                )?,
                (None, Some(format)) => files::inline(
                    s,
                    format.as_str().ok_or("export format must be a string")?,
                    standard,
                )?,
                _ => return Err("export requires exactly one of format or path".into()),
            }
        }
        _ => catalog::run(s, op, Value::Object(fields))?,
    })
}

/// All additional tools support the same optimistic revision guard.
pub(crate) fn tool(
    name: &str,
    description: &str,
    mut properties: Value,
    required: &[&str],
) -> Value {
    properties["ifRevision"] = json!({"type":"integer","minimum":0});
    protocol::tool(name, description, properties, required)
}
