mod arguments;
use arguments::validate_arguments;
mod assist;
mod catalog;
mod components;
mod construction;
mod coordination;
mod delivery;
mod design;
mod disassembly;
mod dispatch;
mod recovery;
pub use disassembly::{run_cli as disassemble_cli, visualize_cli};
use dispatch::dispatch;
mod electrical;
mod extrude_profile;
mod fabrication;
mod feedback;
mod files;
mod fit_surface;
mod history;
mod intelligence;
mod joint_path;
mod mechanical;
mod modelling;
mod motion_coordination;
mod motion_envelope;
mod motion_path;
mod motion_review;
mod part_library;
mod physics;
mod plans;
mod print_design;
mod production;
mod profiles;
mod project_memory;
mod render;
mod reverse;
mod revolve_profile;
mod solve_motion;
mod spatial;
mod structural;
mod surface_error;
mod sweep_tube;
mod units;
mod variants;
mod verify_surfaces;
mod video;
mod vision;
mod workflows;
mod workspace;
pub(crate) use catalog::is_read_only;
pub use files::{
    atomic_write, batch, export, export_standard, export_with_looks, output_directory, read_scene,
    save_preview, save_preview_with_options, write_new, MAX_SCENE_BYTES,
};
pub use render::Preview;
pub use workflows::register_cli;
pub(crate) use workspace::Journal;

use crate::{protocol, session::Session};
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
    let context = recovery::capture(op, &args);
    execute(s, op, args).map_err(|mut fault| {
        recovery::enrich(s, op, &context, &mut fault);
        fault
    })
}

fn execute(s: &mut Session, op: &str, args: Value) -> Result<Value, Fault> {
    let fields = validate(s, op, args)?;
    // A dry run cannot publish a revision, so skip snapshotting the live
    // model into the undo buffer when testing candidates.
    if matches!(op, "load" | "put" | "edit" | "remove")
        || (op == "transaction" && !fields.get("dryRun").is_some_and(|v| v == true))
        || (op == "history" && fields.get("action").is_some_and(|v| v == "checkout"))
    {
        return workspace::record(s, |s| dispatch(s, op, fields));
    }
    dispatch(s, op, fields)
}

fn validate(s: &Session, op: &str, args: Value) -> Result<Map<String, Value>, Fault> {
    validate_arguments(s, op, args, false)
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
