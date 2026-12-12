use super::super::{
    access::idx,
    math::{numbers, Transform, V},
};
use crate::model::valid_name;
use serde_json::{json, Value};
use std::collections::BTreeSet;

type Instances = Vec<(Value, Transform)>;

fn hint(value: &Value) -> Option<&str> {
    value["name"].as_str().filter(|n| valid_name(n))
}

pub(super) fn flatten(doc: &Value) -> Result<(usize, Instances), String> {
    let scene = doc.get("scene").map(idx).transpose()?.unwrap_or(0);
    let roots = doc["scenes"][scene]["nodes"]
        .as_array()
        .ok_or("missing scene roots")?;
    let nodes = doc["nodes"].as_array().ok_or("missing GLB nodes")?;
    let meshes = doc["meshes"].as_array().ok_or("missing GLB meshes")?;
    if roots.len() > nodes.len() || nodes.len() > 65_536 || meshes.len() > 65_536 {
        return Err("too many GLB nodes or meshes".into());
    }
    // An unnamed instance should never steal another node's explicit name
    // simply because its source mesh has the same label.
    let labels: BTreeSet<_> = nodes.iter().filter_map(hint).collect();
    let reserved: BTreeSet<_> = labels
        .iter()
        .copied()
        .chain(meshes.iter().filter_map(hint))
        .collect();
    let mut names = BTreeSet::new();
    let mut serial = 1;
    let mut seen = vec![false; nodes.len()];
    let mut stack: Vec<_> = roots
        .iter()
        .rev()
        .map(|id| (id, Transform::ID, 0))
        .collect();
    let mut result = vec![];
    while let Some((id, parent, depth)) = stack.pop() {
        let index = idx(id)?;
        let n = nodes
            .get(index)
            .filter(|n| n.is_object())
            .ok_or("invalid GLB node")?;
        if depth > 128 || seen[index] {
            return Err("cyclic, repeated or excessive GLB node hierarchy".into());
        }
        seen[index] = true;
        let tr = transform(n, parent)?;
        if let Some(children) = n.get("children") {
            let ids = children.as_array().ok_or("invalid child list")?;
            if ids.len() + stack.len() > nodes.len() {
                return Err("too many scene children".into());
            }
            stack.extend(ids.iter().rev().map(|i| (i, tr, depth + 1)));
        }
        let Some(mesh) = n.get("mesh") else { continue };
        let source = meshes.get(idx(mesh)?).ok_or("mesh index out of bounds")?;
        let mut node = n.clone();
        node.as_object_mut().unwrap().remove("children");
        let name = hint(n)
            .or_else(|| hint(source).filter(|label| !labels.contains(label)))
            .filter(|s| names.insert(*s));
        node["name"] = if let Some(name) = name {
            json!(name)
        } else {
            loop {
                let fallback = format!("part_{serial:04}");
                serial += 1;
                if !reserved.contains(fallback.as_str()) {
                    break Value::String(fallback);
                }
            }
        };
        if depth > 0 {
            let obj = node.as_object_mut().unwrap();
            for k in ["translation", "rotation", "scale"] {
                obj.remove(k);
            }
            obj.insert("matrix".into(), matrix(tr)?);
        } else if n.get("matrix").is_some() {
            matrix(tr)?;
        }
        result.push((node, tr));
    }
    if result.is_empty() {
        return Err("empty GLB scene".into());
    }
    Ok((scene, result))
}

fn transform(node: &Value, parent: Transform) -> Result<Transform, String> {
    if node.get("skin").is_some()
        || node.get("weights").is_some()
        || node["extensions"].get("EXT_mesh_gpu_instancing").is_some()
    {
        return Err("skinning, morphs and GPU instancing are unsupported".into());
    }
    if let Some(m) = node.get("matrix") {
        let m = numbers::<16>(m)?;
        if [m[3], m[7], m[11], m[15]] != [0., 0., 0., 1.]
            || ["translation", "rotation", "scale"]
                .iter()
                .any(|&k| node.get(k).is_some())
        {
            return Err("expected affine matrix or TRS".into());
        }
    }
    if let Some(q) = node.get("rotation") {
        let norm = numbers::<4>(q)?.into_iter().map(|x| x * x).sum::<f32>();
        if (norm - 1.).abs() > 0.0001 {
            return Err("expected unit rotation quaternion".into());
        }
    }
    Ok(parent.compose(Transform::node(node)?))
}

fn matrix(tr: Transform) -> Result<Value, String> {
    let cols = [V(1., 0., 0.), V::UP, V::FRONT].map(|v| tr.direction(v));
    let [a, b, c] = cols.map(V::unit);
    if [a.dot(b), a.dot(c), b.dot(c)]
        .iter()
        .any(|v| v.abs() > 0.0001)
    {
        return Err("cannot flatten a sheared node into glTF TRS".into());
    }
    let mut m = [0f32; 16];
    for (i, v) in cols.into_iter().chain([tr.point(V::ZERO)]).enumerate() {
        if !v.finite() {
            return Err("invalid world transform".into());
        }
        m[i * 4..i * 4 + 3].copy_from_slice(&v.array());
    }
    m[15] = 1.;
    Ok(json!(m))
}
