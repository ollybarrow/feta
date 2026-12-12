use super::{unit, Track};
use serde_json::{json, Value};

pub(super) fn write(
    doc: &mut Value,
    bin: &mut Vec<u8>,
    start: usize,
    name: &str,
    times: &[f32],
    tracks: &[Track],
) -> Result<(), String> {
    let input = append(doc, bin, times.iter().copied().map(|t| [t]), "SCALAR")?;
    doc["accessors"][input]["min"] = json!([times[0]]);
    doc["accessors"][input]["max"] = json!([times[times.len() - 1]]);
    let mut samplers = Vec::new();
    let mut channels = Vec::new();
    for (i, t) in tracks.iter().enumerate() {
        if t.keys.len() != times.len() {
            return Err(format!("sample count mismatch for {}", t.name));
        }
        let mut translation = Vec::new();
        let mut rotation = Vec::new();
        let mut scale = Vec::new();
        let mut previous = t.basis;
        for k in &t.keys {
            let mut q = unit(k.rotation)?;
            if previous.iter().zip(q).map(|(a, b)| a * b).sum::<f64>() < 0. {
                q = q.map(|v| -v);
            }
            previous = q;
            let p: [f32; 3] = std::array::from_fn(|j| (t.pivot[j] + k.offset[j]) as f32);
            let s = k.scale.map(|v| v as f32);
            if p.iter().any(|x| !x.is_finite()) || s.iter().any(|&x| !x.is_finite() || x <= 0.) {
                return Err(format!("invalid translation or scale for {}", t.name));
            }
            translation.push(p);
            rotation.push(q.map(|v| v as f32));
            scale.push(s);
        }
        let node = start + 2 * i;
        let mut channel = |path: &str, output: usize| {
            channels.push(json!({"sampler":samplers.len(),"target":{"node":node,"path":path}}));
            samplers.push(json!({"input":input,"output":output,"interpolation":"LINEAR"}));
        };
        doc["nodes"][node]["translation"] = json!(translation[0]);
        doc["nodes"][node]["rotation"] = json!(rotation[0]);
        doc["nodes"][node]["scale"] = json!(scale[0]);
        if changing(&translation) {
            channel(
                "translation",
                append(doc, bin, translation.into_iter(), "VEC3")?,
            );
        }
        if changing(&rotation) {
            channel("rotation", append(doc, bin, rotation.into_iter(), "VEC4")?);
        }
        if changing(&scale) {
            channel("scale", append(doc, bin, scale.into_iter(), "VEC3")?);
        }
    }
    if channels.is_empty() {
        // A static test rig still needs a valid, playable glTF clip.
        let output = append(
            doc,
            bin,
            times
                .iter()
                .map(|_| tracks[0].keys[0].scale.map(|v| v as f32)),
            "VEC3",
        )?;
        channels.push(json!({"sampler":0,"target":{"node":start,"path":"scale"}}));
        samplers.push(json!({"input":input,"output":output,"interpolation":"LINEAR"}));
    }
    doc["animations"] = json!([{"name":name,"samplers":samplers,"channels":channels}]);
    Ok(())
}

fn changing<T: PartialEq>(data: &[T]) -> bool {
    data.iter().any(|v| v != &data[0])
}

fn append<const N: usize>(
    doc: &mut Value,
    bin: &mut Vec<u8>,
    values: impl ExactSizeIterator<Item = [f32; N]>,
    kind: &str,
) -> Result<usize, String> {
    let offset = bin.len();
    let count = values.len();
    for x in values.flatten() {
        bin.extend(x.to_le_bytes());
    }
    let views = doc["bufferViews"]
        .as_array_mut()
        .ok_or("missing buffer views")?;
    let view = views.len();
    views.push(json!({"buffer":0,"byteOffset":offset,"byteLength":bin.len()-offset}));
    let accessors = doc["accessors"].as_array_mut().ok_or("missing accessors")?;
    let id = accessors.len();
    accessors.push(json!({"bufferView":view,"componentType":5126,"count":count,"type":kind}));
    Ok(id)
}
