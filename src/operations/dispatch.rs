use super::{catalog, files, history, plans, render, required, reverse, workspace, Fault, Session};
use crate::{model, protocol};
use serde_json::{json, Map, Value};

pub(super) fn dispatch(
    s: &mut Session,
    op: &str,
    mut fields: Map<String, Value>,
) -> Result<Value, Fault> {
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
                    fields.get("looks"),
                )?,
                (None, Some(format)) => files::inline(
                    s,
                    format.as_str().ok_or("export format must be a string")?,
                    standard,
                    fields.get("looks"),
                )?,
                _ => return Err("export requires exactly one of format or path".into()),
            }
        }
        _ => catalog::run(s, op, Value::Object(fields))?,
    })
}
