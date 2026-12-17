use super::{idx, HashMap, Value};

pub(super) fn materials(doc: &mut Value) -> Result<Vec<usize>, String> {
    let mut ids = HashMap::new();
    let mut map = Vec::new();
    if let Some(list) = doc.get_mut("materials") {
        let items = list.as_array_mut().ok_or("invalid material list")?;
        for item in std::mem::take(items) {
            let id = ids.entry(item.to_string()).or_insert_with(|| {
                items.push(item);
                items.len() - 1
            });
            map.push(*id);
        }
    }
    Ok(map)
}

// A quantization transform belongs only on a unique, untransformed leaf.
pub(super) fn leaves(doc: &Value, count: usize) -> Result<Vec<Option<usize>>, String> {
    let mut refs = vec![0; count];
    let mut result = vec![None; count];
    let nodes = doc["nodes"].as_array().ok_or("missing nodes")?;
    for (i, node) in nodes.iter().enumerate() {
        if let Some(id) = node.get("mesh") {
            let m = idx(id)?;
            let uses = refs.get_mut(m).ok_or("unknown mesh")?;
            *uses += 1;
            let plain = [
                "children",
                "camera",
                "scale",
                "translation",
                "rotation",
                "matrix",
                "extensions",
            ]
            .iter()
            .all(|key| node.get(*key).is_none());
            result[m] = (*uses == 1 && plain).then_some(i);
        }
    }
    Ok(result)
}
