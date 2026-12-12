use super::{session, Snapshot};
use crate::semantic;
use serde_json::{json, Value};

/// Resolve names without returning vertex arrays or inline texture data.
pub fn describe(model: &Snapshot, revision: u64, selector: Option<&str>) -> Result<Value, String> {
    let s = session(model)?;
    let names = selector.map(|q| semantic::select(model, q)).transpose()?;
    let mut report = s.inspect(None)?;
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    let mut vertices = 0;
    let mut triangles = 0;
    let meshes = report["meshes"]
        .as_array_mut()
        .ok_or("missing mesh statistics")?;
    meshes.retain(|m| {
        names
            .as_ref()
            .is_none_or(|n| n.contains(m["name"].as_str().unwrap_or_default()))
    });
    for mesh in s.meshes() {
        if names.as_ref().is_some_and(|n| !n.contains(&mesh.name)) {
            continue;
        }
        vertices += mesh.positions.len();
        triangles += mesh.indices.len() / 3;
        for p in &mesh.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let count = meshes.len();
    report["parts"] = json!(count);
    report["triangles"] = json!(triangles);
    report["vertices"] = json!(vertices);
    report["revision"] = json!(revision);
    report["groups"] = json!(model.groups);
    report["bounds"] = if count == 0 {
        Value::Null
    } else {
        json!({"min":lo,"max":hi})
    };
    Ok(report)
}
