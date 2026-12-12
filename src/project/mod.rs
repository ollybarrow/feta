//! Versioned models keep semantic metadata alongside a portable Feta v1 scene.
mod action;
mod diff;
mod merge;
mod query;

pub use action::Action;
pub use diff::diff;
pub use merge::merge;
pub use query::describe;

use crate::{
    glb, history::Store, model::Scene, operations::MAX_SCENE_BYTES, semantic, session::Session,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub scene: Scene,
    #[serde(default)]
    pub groups: BTreeMap<String, Group>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub role: String,
    #[serde(default)]
    pub members: Vec<String>,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub locked: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub base: u64,
    pub message: String,
    pub ops: Vec<Value>,
}

pub const MAX_PROJECT_INPUT: u64 = MAX_SCENE_BYTES * 2;

pub fn session(model: &Snapshot) -> Result<Session, String> {
    semantic::validate(model)?;
    let mut s = Session::default();
    s.load(model.scene.clone())?;
    Ok(s)
}

/// A committed model must still fit the CLI's scene loader and default Packed exporter.
pub fn validate(model: &Snapshot) -> Result<(), String> {
    let s = portable_session(model)?;
    glb::packed(&s.meshes())?;
    Ok(())
}

/// Validate snapshot round-tripping once before a caller's own export.
pub(crate) fn portable_session(model: &Snapshot) -> Result<Session, String> {
    if model.scene.parts.is_empty() {
        return Err("a model requires at least one part".into());
    }
    let bytes = serde_json::to_vec(&model.scene).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_SCENE_BYTES {
        return Err("edited scene exceeds 8 MiB".into());
    }
    // A native transformation bypasses the wire format's limits. Reject
    // invalid or oversized round trips before publishing any part objects.
    let _: Scene = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let group_bytes = serde_json::to_vec(&model.groups).map_err(|e| e.to_string())?;
    let overhead = br#"{"scene":,"groups":}"#.len();
    if (bytes.len() + group_bytes.len() + overhead) as u64 > MAX_PROJECT_INPUT {
        return Err("snapshot with semantic groups exceeds 16 MiB".into());
    }
    session(model)
}

pub fn edit(store: &Store, branch: &str, patch: Edit) -> Result<u64, String> {
    if store.branches()?.get(branch) != Some(&patch.base) {
        return Err(format!(
            "stale base or unknown branch {branch:?}, check branches"
        ));
    }
    if patch.ops.is_empty() {
        return Err("edit needs at least one operation".into());
    }
    let old = store.read(patch.base)?;
    let next = semantic::apply(&old, &patch.ops)?;
    if next == old {
        return Err("edit has no effect".into());
    }
    validate(&next)?;
    store.commit(branch, patch.base, &next, &patch.message, None)
}
