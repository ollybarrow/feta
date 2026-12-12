mod connect;
#[cfg(test)]
mod tests;
use super::{glb, idx, payload, Document, Imported};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const MAX_NODES: usize = 16_384;
const LIMIT: usize = 256 << 20;

/// Split triangle-list instances into vertex-connected islands. Attributes,
/// material bindings and existing compressed streams are shared unchanged.
/// Names follow triangle order. The first island keeps the source name.
pub fn split(input: Imported) -> Result<Imported, String> {
    if input.base.len() > LIMIT {
        return Err("split input exceeds 256 MiB".into());
    }
    selected(input, &[])
}
pub(crate) fn selected(input: Imported, mask: &[bool]) -> Result<Imported, String> {
    let mut data = Document::from_bytes(input.base.clone())?;
    if data.doc["scene"] != 0 || !data.doc["scenes"][0]["nodes"].is_array() {
        return Err("split expects an imported, flat GLB".into());
    }
    let mut bin = payload(&input.base, &data.doc)?.to_vec();
    let src = data
        .doc
        .get_mut("nodes")
        .and_then(Value::as_array_mut)
        .map(std::mem::take)
        .ok_or("missing GLB nodes")?;
    let mut wanted = BTreeSet::new();
    for (i, node) in src.iter().enumerate() {
        if mask.is_empty() || mask.get(i) == Some(&true) {
            wanted.insert(idx(&node["mesh"])?);
        }
    }
    let mut names: BTreeSet<_> = input.meshes.iter().map(|m| m.name.clone()).collect();
    let mut cache = BTreeMap::new();
    let mut nodes = vec![];
    let mut vertices = 0;
    let mut extra = 0;
    for (i, node) in src.iter().enumerate() {
        let mesh = idx(&node["mesh"])?;
        let prim = &data.doc["meshes"][mesh]["primitives"];
        let supports = prim
            .as_array()
            .is_some_and(|p| p.len() == 1 && p[0].get("mode").is_none_or(|m| m == 4));
        if !wanted.contains(&mesh) || (!mask.is_empty() && !supports) {
            vertices += input
                .meshes
                .get(i)
                .ok_or("missing imported geometry")?
                .positions
                .len();
            nodes.push(node.clone());
            continue;
        }
        let name = node["name"].as_str().ok_or("missing imported mesh name")?;
        if let std::collections::btree_map::Entry::Vacant(entry) = cache.entry(mesh) {
            let groups = connect::components(&data, mesh)?;
            let parts = partition(&mut data.doc, &mut bin, mesh, groups.lists, &mut extra)?;
            entry.insert((groups.vertices, parts));
        }
        let (count, parts) = &cache[&mesh];
        vertices += count * parts.len();
        if vertices > 12_000_000 || nodes.len() + parts.len() > MAX_NODES {
            return Err("island split exceeds 12M shared vertices or 16384 nodes".into());
        }
        check_cost(&mut extra, node, parts.len())?;
        let mut next = 2;
        for (j, &part) in parts.iter().enumerate() {
            let mut n = node.clone();
            n["mesh"] = json!(part);
            if j > 0 {
                loop {
                    let mut candidate = format!("{name}.island_{next}");
                    if candidate.len() > 128 {
                        candidate = format!("part_{}.island_{next}", i + 1);
                    }
                    next += 1;
                    if names.insert(candidate.clone()) {
                        n["name"] = Value::String(candidate);
                        break;
                    }
                }
            }
            nodes.push(n);
        }
    }
    if nodes.len() == src.len() {
        return Ok(input);
    }
    drop(input);
    let mut doc = data.doc;
    doc["scenes"][0]["nodes"] = json!((0..nodes.len()).collect::<Vec<_>>());
    doc["nodes"] = Value::Array(nodes);
    doc["buffers"][0]["byteLength"] = json!(bin.len());
    let json = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
    glb(&crate::glb::container(&json, &bin)?)
}

fn check_cost(extra: &mut usize, obj: &Value, count: usize) -> Result<(), String> {
    if count > 1 {
        let cost = serde_json::to_vec(obj).map_err(|e| e.to_string())?.len() + 256;
        *extra = extra.saturating_add(cost.saturating_mul(count - 1));
        if *extra > LIMIT {
            return Err("split metadata exceeds 256 MiB".into());
        }
    }
    Ok(())
}

fn partition(
    doc: &mut Value,
    bin: &mut Vec<u8>,
    source: usize,
    lists: Vec<Vec<u32>>,
    extra: &mut usize,
) -> Result<Vec<usize>, String> {
    if lists.len() == 1 {
        return Ok(vec![source]);
    }
    let mesh = doc["meshes"][source].clone();
    check_cost(extra, &mesh, lists.len())?;
    let mut result = Vec::with_capacity(lists.len());
    for ids in lists {
        let start = bin.len();
        let narrow = ids.iter().all(|&x| x < u16::MAX as u32);
        let width = if narrow { 2 } else { 4 };
        if start + ids.len() * width > LIMIT {
            return Err("split geometry exceeds 256 MiB".into());
        }
        for id in &ids {
            bin.extend_from_slice(&id.to_le_bytes()[..width]);
        }
        let views = doc["bufferViews"]
            .as_array_mut()
            .ok_or("missing buffer views")?;
        let view = views.len();
        views.push(
            json!({"buffer":0,"target":34963,"byteOffset":start,"byteLength":bin.len()-start}),
        );
        bin.resize(bin.len().next_multiple_of(4), 0);
        let accessors = doc["accessors"].as_array_mut().ok_or("missing accessors")?;
        let accessor = accessors.len();
        accessors.push(
            json!({"bufferView":view,"componentType":if narrow{5123}else{5125},
           "count":ids.len(),"type":"SCALAR"}),
        );
        let mut part = mesh.clone();
        part["primitives"][0]["indices"] = json!(accessor);
        let meshes = doc["meshes"].as_array_mut().ok_or("missing meshes")?;
        if result.is_empty() {
            meshes[source] = part;
            result.push(source);
        } else {
            result.push(meshes.len());
            meshes.push(part);
        }
    }
    Ok(result)
}
