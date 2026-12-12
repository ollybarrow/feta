use super::{
    access::{idx, Document},
    math::{Transform, V},
};
use crate::{collision::Collider, model::Mesh};
use std::collections::{BTreeMap, BTreeSet};

/// Read selected surfaces from Feta's static export before adding articulation.
/// One leaf node and indexed primitive per part, including its unpack transform.
pub(crate) fn colliders(
    bytes: &[u8],
    names: &BTreeSet<String>,
) -> Result<BTreeMap<String, Collider>, String> {
    let d = Document::from_bytes(bytes.to_vec())?;
    let mut out = BTreeMap::new();
    for node in d.doc["nodes"].as_array().ok_or("missing nodes")? {
        let name = node["name"].as_str().ok_or("missing mesh name")?;
        if !names.contains(name) {
            continue;
        }
        let tr = Transform::node(node)?;
        let p = &d.doc["meshes"][idx(&node["mesh"])?]["primitives"][0];
        let pos = d.accessor(&p["attributes"]["POSITION"])?;
        let ids = d.accessor(&p["indices"])?;
        if pos.dims != 3 {
            return Err("invalid exported positions".into());
        }
        let mesh = Mesh {
            positions: (0..pos.count)
                .map(|i| {
                    tr.point(V(pos.get(i, 0), pos.get(i, 1), pos.get(i, 2)))
                        .array()
                })
                .collect(),
            indices: (0..ids.count)
                .map(|i| ids.index(i))
                .collect::<Result<_, _>>()?,
            ..Default::default()
        };
        out.insert(name.to_owned(), Collider::new(&mesh));
    }
    if out.len() != names.len() {
        return Err("missing exported clearance mesh".into());
    }
    Ok(out)
}
