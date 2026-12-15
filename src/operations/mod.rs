mod files;
mod history;
mod plans;
mod render;
mod reverse;
pub use files::{
    atomic_write, batch, export, export_standard, output_directory, read_scene, save_preview,
    save_preview_with_options, write_new, MAX_SCENE_BYTES,
};
pub use render::Preview;

use crate::{model, protocol, session::Session};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Map, Value};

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
    let allowed: &[&str] = match op {
        "schema" | "check_update" => &[],
        "reverse" => &["glbBase64", "split", "toleranceMm", "ifRevision"],
        "understand" => &["glbBase64", "animate", "ifRevision"],
        "parametric" => &["plan", "groups", "overrides", "ifRevision"],
        "animate" => &[
            "plan",
            "groups",
            "overrides",
            "repair",
            "format",
            "standard",
            "ifRevision",
        ],
        "history" => &[
            "action",
            "dir",
            "branch",
            "from",
            "to",
            "at",
            "select",
            "patch",
            "ifRevision",
        ],
        "load" => &["scene", "ifRevision"],
        "put" => &["part", "ifRevision"],
        "edit" => &["name", "changes", "ifRevision"],
        "remove" => &["name", "ifRevision"],
        "inspect" => &["name"],
        "preview" => &[
            "view",
            "size",
            "resolution",
            "studio",
            "samples",
            "exposure",
            "background",
            "transparent",
            "keepShadow",
        ],
        "batch" => &["dir", "formats", "ifRevision"],
        "assembly" | "electronics" | "tolerance" | "wiring" => &["plan", "dir", "ifRevision"],
        "print" => &["dir", "settings", "ifRevision"],
        "export" => &["path", "format", "standard", "ifRevision"],
        _ => {
            return Err(Fault {
                code: "unknown_operation".into(),
                message: format!("unknown operation {op}"),
                report: None,
            })
        }
    };
    let Value::Object(mut fields) = args else {
        return Err("args must be an object".into());
    };
    for (field, value) in &fields {
        if !allowed.contains(&field.as_str()) {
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
    Ok(match op {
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
        _ => unreachable!("operation already validated"),
    })
}
