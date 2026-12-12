mod files;
mod history;
pub use files::{
    atomic_write, export, export_standard, read_scene, save_preview, write_new, MAX_SCENE_BYTES,
};

use crate::{model, preview, protocol, session::Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Map, Value};

#[derive(Debug, Serialize)]
pub struct Fault {
    pub code: String,
    pub message: String,
}
impl From<String> for Fault {
    fn from(message: String) -> Self {
        Self {
            code: "invalid_request".into(),
            message,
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
        "schema" => &[],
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
        "preview" => &["view", "size"],
        "export" => &["path", "format", "standard", "ifRevision"],
        _ => {
            return Err(Fault {
                code: "unknown_operation".into(),
                message: format!("unknown operation {op}"),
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
                message: format!(
                    "expected revision {expected}; current revision is {}",
                    s.revision
                ),
            });
        }
    }
    Ok(match op {
        "schema" => protocol::schema(),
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
        "preview" => {
            let view: String = fields
                .remove("view")
                .map(serde_json::from_value)
                .transpose()?
                .unwrap_or_else(|| "iso".into());
            let size = fields
                .remove("size")
                .map(serde_json::from_value)
                .transpose()?
                .unwrap_or(384);
            let png = preview::png(&s.meshes(), &view, size)?;
            json!({"pngBase64":STANDARD.encode(png),"view":view,"size":size})
        }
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
                    format.as_str().ok_or("export format must be glb or json")?,
                    standard,
                )?,
                _ => return Err("export requires exactly one of format or path".into()),
            }
        }
        _ => unreachable!("operation already validated"),
    })
}
