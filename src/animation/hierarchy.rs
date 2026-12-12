use super::{rotate, unit, Track};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

// Give each joint an animated TRS followed by a fixed return to rest space.
// The original mesh nodes retain all Packed dequantization transforms.
pub(super) fn attach(doc: &mut Value, tracks: &[Track]) -> Result<usize, String> {
    let source = doc["nodes"].as_array().ok_or("missing nodes")?;
    let start = source.len();
    if doc["scene"] != 0 || doc["scenes"][0]["nodes"] != json!((0..start).collect::<Vec<_>>()) {
        return Err("expected a flat Feta scene".into());
    }
    let mut by_name = BTreeMap::new();
    for (i, n) in source.iter().enumerate() {
        let name = n["name"].as_str().ok_or("missing mesh name")?;
        if n.get("children").is_some() || !n["mesh"].is_u64() || by_name.insert(name, i).is_some() {
            return Err("expected distinct named mesh nodes".into());
        }
    }
    let mut names: BTreeSet<_> = by_name.keys().map(|s| s.to_string()).collect();
    let mut claimed = vec![false; start];
    let mut children = vec![vec![]; tracks.len()];
    let mut depth = vec![1; tracks.len()];
    let mut roots = Vec::new();
    for (i, t) in tracks.iter().enumerate() {
        let outer = start + 2 * i;
        if let Some(p) = t.parent {
            if p >= i || depth[p] >= 128 {
                return Err(format!("invalid parent or excessive depth for {}", t.name));
            }
            depth[i] = depth[p] + 1;
            children[p].push(outer);
        } else {
            roots.push(outer);
        }
        for name in &t.nodes {
            let j = *by_name
                .get(name.as_str())
                .ok_or_else(|| format!("unknown mesh {name}"))?;
            if claimed[j] {
                return Err(format!("{name} belongs to several joints"));
            }
            claimed[j] = true;
            children[i].push(j);
        }
    }
    roots.extend((0..start).filter(|&i| !claimed[i]));
    doc["scenes"][0]["nodes"] = json!(roots);
    let nodes = doc["nodes"].as_array_mut().ok_or("missing nodes")?;
    for (t, members) in tracks.iter().zip(children) {
        if t.name.trim().is_empty() || members.is_empty() {
            return Err(format!("empty or unnamed joint {:?}", t.name));
        }
        let [x, y, z, w] = unit(t.basis)?;
        let inverse = [-x, -y, -z, w];
        let translation = rotate(inverse, t.pivot.map(|x| -x));
        if !translation.iter().all(|&x| (x as f32).is_finite()) {
            return Err("invalid joint pivot".into());
        }
        let mut name = t.name.clone();
        while !names.insert(name.clone()) {
            name.push('_');
        }
        nodes.push(json!({"name":name,"children":[nodes.len()+1]}));
        nodes.push(json!({"rotation":inverse,"translation":translation,"children":members}));
    }
    Ok(start)
}
