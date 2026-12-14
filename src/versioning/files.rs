use feta::{
    exchange, glb,
    operations::{write_new, Fault},
    project::{self, Edit, Snapshot},
    protocol::parse_unique,
};
use serde_json::{json, Value};
use std::{fs::File, io::Read, path::Path};

pub(crate) fn input(path: &str) -> Result<Vec<u8>, Fault> {
    let mut bytes = Vec::new();
    let limit = project::MAX_PROJECT_INPUT;
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err("project input exceeds 16 MiB".into());
    }
    Ok(bytes)
}

pub fn initial(path: &str) -> Result<Snapshot, Fault> {
    Ok(source(path)?.0)
}
pub(crate) fn source(path: &str) -> Result<(Snapshot, bool), Fault> {
    let data = input(path)?;
    // Parse directly for strict v1 duplicate-key and numeric validation.
    match serde_json::from_slice(&data) {
        Ok(scene) => Ok((
            Snapshot {
                scene,
                groups: Default::default(),
            },
            false,
        )),
        Err(e) => {
            let snapshot = parse_unique(&data)?;
            if !snapshot.is_object() {
                return Err("expected a scene or snapshot object".into());
            }
            serde_json::from_value(snapshot)
                .map(|s| (s, true))
                .map_err(|s| format!("invalid scene ({e}) or snapshot ({s})").into())
        }
    }
}
pub fn patch(path: &str) -> Result<Edit, Fault> {
    let edit = parse_unique(&input(path)?)?;
    if !edit.is_object() {
        return Err("expected an edit object".into());
    }
    Ok(serde_json::from_value(edit)?)
}

pub fn export(
    model: &Snapshot,
    revision: u64,
    flags: &[String],
    path: &str,
) -> Result<Value, Fault> {
    const EXPECTED: &str =
        "expected .glb [--standard], .json [--snapshot], .step, .stp, .obj, .stl, .iges, .igs, .3mf, .usdz, .ply, .fbx, .dxf, .pdf or .svg";
    let file = Path::new(path);
    let ext = file.extension().and_then(|s| s.to_str());
    let session = project::session(model)?;
    let mut result = session.summary();
    result["revision"] = json!(revision);
    let data = match (ext, flags) {
        (Some("json"), []) => serde_json::to_vec(&model.scene)?,
        (Some("json"), [f]) if f == "--snapshot" => serde_json::to_vec(model)?,
        (Some("glb"), [f]) if f == "--standard" => glb::standard(&session.meshes())?,
        (Some("glb"), []) => {
            let (bytes, tris, verts) = glb::packed_with_counts(&session.meshes())?;
            result["triangles"] = json!(tris);
            result["vertices"] = json!(verts);
            bytes
        }
        (Some(ext), []) => exchange::Format::from_extension(ext)
            .ok_or(EXPECTED)?
            .encode(&session.meshes())?,
        _ => return Err(EXPECTED.into()),
    };
    write_new(file, &data, |_| Ok(()))?;
    result["bytes"] = json!(data.len());
    result["path"] = json!(path);
    Ok(result)
}
