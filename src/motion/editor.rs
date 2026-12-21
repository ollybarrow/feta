//! A rest mesh and editable, explicit part assignments for the motion editor.
//! Native export remains responsible for evaluating all motion checks.
use super::{plan::Kind, Plan, Rig, Targets};
use crate::{
    glb,
    inspect::{import::Imported, video::Video},
    params,
    project::{self, Snapshot},
};
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Serialize)]
pub struct Project {
    pub scene: Value,
    pub plan: Value,
}

/// Resolve group and role selectors against the original snapshot.
pub fn native(source: &Snapshot, spec: Option<Value>) -> Result<Project, String> {
    let session = project::portable_session(source)?;
    build(
        glb::standard(&session.meshes())?,
        Targets::Native(source),
        spec,
    )
}

/// Use the same flattened node names as `animate_glb`, including unnamed instances.
pub fn imported(source: Imported, spec: Option<Value>) -> Result<Project, String> {
    let targets = Targets::Imported(source.meshes.iter().map(|m| (m.name.as_str(), m)).collect());
    build(source.base, targets, spec)
}

fn build(base: Vec<u8>, targets: Targets<'_>, spec: Option<Value>) -> Result<Project, String> {
    let plan = match spec {
        None => json!({"name":"Motion","duration":3,"fps":24,"joints":[]}),
        Some(raw) => prepare(&targets, raw)?.0,
    };
    Ok(Project {
        scene: Video::director_rest(base)?,
        plan,
    })
}

pub(super) fn prepare(targets: &Targets<'_>, mut raw: Value) -> Result<(Value, Plan, Rig), String> {
    // Deserialize before resolving to reject expressions, repairs and geometry edits.
    // Resolve again for the same $$ string escapes as native animation.
    let literal = |v| {
        serde_json::from_value::<Plan>(v)
            .map_err(|e| format!("editor expects a literal motion plan: {e}"))
    };
    literal(raw.clone())?;
    let (resolved, _) = params::resolve(&raw, &Default::default())?;
    let plan = literal(resolved)?;
    if plan.joints.iter().any(|j| j.kind == Kind::Link) {
        return Err("editor supports hinge and slider joints only".into());
    }
    let rig = Rig::build(targets, &plan)?;
    if let Some(failure) = rig.summary().iter().find(|j| j["pass"] == false) {
        return Err(format!("joint {} exceeds its limits", failure["joint"]));
    }

    // Expand selectors by identity. Rig order is topological, whereas the
    // editor and the exported plan retain the author's original joint order.
    for (i, joint) in plan.joints.iter().enumerate() {
        let fields = raw["joints"][i]
            .as_object_mut()
            .ok_or("expected joint object")?;
        if fields.get("drive").is_some_and(Value::is_array) {
            return Err("expected a drive object".into());
        }
        let track = &rig.states[rig.index[&joint.id]].track;
        let parts = track
            .nodes
            .iter()
            .map(|name| Value::String(format!("part:{name}")));
        fields.insert("parts".into(), Value::Array(parts.collect()));
        fields.remove("except");
    }
    if serde_json::to_vec(&raw).map_err(|e| e.to_string())?.len() as u64
        > project::MAX_PROJECT_INPUT
    {
        return Err("expanded editor plan exceeds the 16 MiB replay limit".into());
    }
    Ok((raw, plan, rig))
}
