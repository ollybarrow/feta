//! Attach rigid and telescoping joints to a Feta GLB without rewriting mesh streams.
//! The first sample is also the pose shown by static viewers.
mod clip;
mod hierarchy;
mod sample;
#[cfg(test)]
mod tests;

use serde_json::Value;

pub(crate) use sample::interpolate::slerp;
pub use sample::pose;
pub(crate) use sample::{first_pose, sampler};

/// Rotations use glTF's [x, y, z, w] convention. Scale acts in the joint basis.
#[derive(Debug, Clone, Copy)]
pub struct Key {
    pub rotation: [f64; 4],
    pub offset: [f64; 3],
    pub scale: [f64; 3],
}

/// Parent indices refer to earlier tracks. Mesh names and pivots use rest space.
/// The local action is T(pivot + offset) R(key) S(key) R(basis)⁻¹ T(-pivot).
#[derive(Debug, Clone)]
pub struct Track {
    pub name: String,
    pub parent: Option<usize>,
    pub nodes: Vec<String>,
    pub pivot: [f64; 3],
    pub basis: [f64; 4],
    pub keys: Vec<Key>,
}

/// Add a single linear clip, sharing sample times between all moving channels.
pub fn encode(base: &[u8], name: &str, times: &[f32], tracks: &[Track]) -> Result<Vec<u8>, String> {
    let (mut doc, data) = open(base)?;
    if name.trim().is_empty() || tracks.is_empty() || doc.get("animations").is_some() {
        return Err("expected a named clip, joints and a static GLB".into());
    }
    timeline(times)?;
    let start = hierarchy::attach(&mut doc, tracks)?;
    let mut bin = data.to_vec();
    clip::write(&mut doc, &mut bin, start, name, times, tracks)?;
    save(doc, &bin)
}

fn timeline(times: &[f32]) -> Result<(), String> {
    if times.is_empty()
        || times.iter().any(|&t| !t.is_finite() || t < 0.)
        || times.windows(2).any(|w| w[1] <= w[0])
    {
        return Err("expected increasing nonnegative sample times in seconds".into());
    }
    Ok(())
}

fn unit(q: [f64; 4]) -> Result<[f64; 4], String> {
    let len = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !len.is_finite() || (len - 1.).abs() > 1e-4 {
        return Err("expected a unit quaternion".into());
    }
    Ok(q.map(|x| x / len))
}

// Only inspect the container. Packed geometry can stay compressed throughout.
fn open(bytes: &[u8]) -> Result<(Value, &[u8]), String> {
    let word = |b: &[u8]| b.first_chunk().map(|v| u32::from_le_bytes(*v) as usize);
    if bytes.len() < 28
        || &bytes[..8] != b"glTF\x02\0\0\0"
        || word(&bytes[8..]) != Some(bytes.len())
        || &bytes[16..20] != b"JSON"
    {
        return Err("expected a binary glTF 2.0 file".into());
    }
    let n = word(&bytes[12..]).ok_or("missing JSON length")?;
    let (meta, rest) = bytes[20..]
        .split_at_checked(n)
        .ok_or("invalid JSON length")?;
    if rest.get(4..8) != Some(b"BIN\0") || word(rest) != Some(rest.len() - 8) {
        return Err("invalid binary chunk".into());
    }
    let bin = &rest[8..];
    let doc: Value = serde_json::from_slice(meta).map_err(|e| e.to_string())?;
    let buf = doc["buffers"].get(0).ok_or("missing GLB buffer")?;
    if buf.get("uri").is_some() || buf["byteLength"] != bin.len() || !bin.len().is_multiple_of(4) {
        return Err("expected an aligned, embedded Feta buffer".into());
    }
    for key in ["accessors", "bufferViews", "nodes"] {
        if !doc[key].is_array() {
            return Err(format!("expected GLB {key}"));
        }
    }
    Ok((doc, bin))
}

fn save(mut doc: Value, bin: &[u8]) -> Result<Vec<u8>, String> {
    doc["buffers"][0]["byteLength"] = bin.len().into();
    crate::glb::container(&serde_json::to_vec(&doc).map_err(|e| e.to_string())?, bin)
}

/// Apply a normalized quaternion to a rest-space point.
pub(crate) fn rotate([x, y, z, w]: [f64; 4], p: [f64; 3]) -> [f64; 3] {
    use crate::model::math::{add, cross, scale};
    let u = [x, y, z];
    let v = cross(u, p);
    add(p, scale(add(cross(u, v), scale(v, w)), 2.))
}
