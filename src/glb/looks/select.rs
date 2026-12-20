use super::{read, write, EXT};
use crate::inspect::access::idx;
use serde_json::{json, Value};
use std::collections::HashSet;

/// List selectable names in file order. Plain GLBs have no alternatives.
pub fn list(bytes: &[u8]) -> Result<Vec<String>, String> {
    let (doc, _) = read(bytes)?;
    names(&doc)
}

fn array(v: &Value) -> Result<&[Value], String> {
    v.as_array()
        .filter(|a| !a.is_empty())
        .map(Vec::as_slice)
        .ok_or_else(|| "expected a nonempty material variant array".into())
}

fn names(doc: &Value) -> Result<Vec<String>, String> {
    let used = doc["extensionsUsed"]
        .as_array()
        .is_some_and(|a| a.iter().any(|s| s == EXT));
    let root = doc["extensions"].get(EXT);
    if !used && root.is_none() {
        return Ok(Vec::new());
    }
    if !used {
        return Err(format!("{EXT} missing from extensionsUsed"));
    }
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    for item in array(&root.ok_or("missing material variants")?["variants"])? {
        let name = item["name"].as_str().ok_or("missing variant name")?;
        if name.is_empty() || !seen.insert(name) {
            return Err(format!("empty or duplicate variant name {name:?}"));
        }
        names.push(name.to_owned());
    }
    Ok(names)
}

fn remove_extension(object: &mut Value) -> Result<(), String> {
    if let Some(ext) = object.get_mut("extensions") {
        let data = ext.as_object_mut().ok_or("invalid GLB extensions")?;
        data.remove(EXT);
        if data.is_empty() {
            object.as_object_mut().unwrap().remove("extensions");
        }
    }
    Ok(())
}

fn binding(
    ext: &Value,
    target: usize,
    count: usize,
    materials: usize,
) -> Result<Option<usize>, String> {
    let mut seen = HashSet::new();
    let mut selected = None;
    for mapping in array(&ext["mappings"])? {
        let material = idx(&mapping["material"])?;
        if material >= materials {
            return Err("variant references missing material".into());
        }
        for value in array(&mapping["variants"])? {
            let variant = idx(value)?;
            if variant >= count || !seen.insert(variant) {
                return Err("unknown or repeated variant on primitive".into());
            }
            if variant == target {
                selected = Some(material);
            }
        }
    }
    Ok(selected)
}

/// Bake one named look into the default material bindings. Geometry, textures
/// and unrelated extensions keep their indices and the BIN chunk stays intact.
pub fn select(bytes: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let (mut doc, bin) = read(bytes)?;
    let names = names(&doc)?;
    let target = names
        .iter()
        .position(|s| s == name)
        .ok_or_else(|| format!("unknown variant {name:?}, available {names:?}"))?;
    let materials = array(&doc["materials"])?.len();
    let meshes = doc
        .get_mut("meshes")
        .and_then(Value::as_array_mut)
        .ok_or("missing meshes")?;
    for mesh in meshes {
        let primitives = mesh
            .get_mut("primitives")
            .and_then(Value::as_array_mut)
            .ok_or("missing GLB primitives")?;
        for prim in primitives {
            if let Some(ext) = prim["extensions"].get(EXT) {
                if let Some(id) = binding(ext, target, names.len(), materials)? {
                    prim["material"] = json!(id);
                }
                remove_extension(prim)?;
            }
        }
    }
    remove_extension(&mut doc)?;
    for key in ["extensionsUsed", "extensionsRequired"] {
        if let Some(field) = doc.get_mut(key) {
            let items = field.as_array_mut().ok_or("invalid GLB extension list")?;
            items.retain(|s| s != EXT);
            if items.is_empty() {
                doc.as_object_mut().unwrap().remove(key);
            }
        }
    }
    write(&doc, bin)
}
