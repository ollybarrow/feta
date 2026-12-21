//! Bake world-space motion against the vertices already posed at frame zero.
use super::Video;
use crate::{
    animation,
    inspect::{access::idx, math::Transform, V},
    model::math::{add, cross, dot, scale, sub},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

#[cfg(test)]
mod tests;

type Affine = [[f32; 3]; 4];
const ID: Affine = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0.; 3]];
const NODE_LIMIT: &str =
    "director motion exceeds 4,000,000 node samples; shorten the clip or lower fps";

pub(super) fn tracks(video: &Video) -> Result<Option<Value>, String> {
    let Some(clip) = &video.playback else {
        return Ok(None);
    };
    let (fps, duration) = (clip.fps, clip.duration);
    if duration > 600. {
        return Err("director motion supports clips up to 600 seconds".into());
    }
    // Include the last clamped pose even if the original cut ends earlier.
    let frames = (duration * f64::from(fps)).ceil() as usize + 1;
    let count = video.world.meshes.len();
    // 48 raw bytes or 64 base64 bytes per mesh sample, before static elimination.
    if count > 1_000_000 / frames {
        return Err(
            "director motion exceeds 1,000,000 mesh samples; shorten the clip or lower fps".into(),
        );
    }
    // Video::from_animation already checked all keys. Sample the TRS streams
    // directly without re-encoding a GLB or decompressing geometry per frame.
    let mut sampler = animation::sampler(&clip.bytes, false)?;
    let mut initial = Vec::with_capacity(count);
    transforms(sampler.at(0.)?, frames, &mut initial)?;
    if initial.len() != count {
        return Err("director motion does not match the scene mesh count".into());
    }
    let mut current = Vec::with_capacity(count);
    let mut data = vec![Vec::new(); count];
    for frame in 1..frames {
        current.clear();
        let doc = sampler.at(frame as f64 / f64::from(fps))?;
        transforms(doc, frames, &mut current)?;
        for ((&base, &pose), track) in initial.iter().zip(&current).zip(&mut data) {
            if pose == base && track.is_empty() {
                continue;
            }
            // Delay allocation until the first moving sample.
            if track.is_empty() {
                track.reserve_exact(frames * 48);
                for _ in 0..frame {
                    append(track, ID);
                }
            }
            append(
                track,
                if pose == base {
                    ID
                } else {
                    relative(base, pose)?
                },
            );
        }
    }
    let mut result = json!({"fps":fps,"duration":duration,"frames":frames});
    result["tracks"] = Value::Array(
        data.into_iter()
            .map(|bytes| {
                if bytes.is_empty() {
                    Value::Null
                } else {
                    Value::String(STANDARD.encode(bytes))
                }
            })
            .collect(),
    );
    Ok(Some(result))
}

fn append(bytes: &mut Vec<u8>, matrix: Affine) {
    for v in matrix.into_iter().flatten() {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
}

// Match World::from_doc's active scene, pre-order mesh instances and TRS math.
// The hierarchy is fixed and was cycle-checked when loading the first pose.
fn transforms(doc: &Value, frames: usize, out: &mut Vec<Affine>) -> Result<(), String> {
    let mut remaining = 4_000_000 / frames;
    let nodes = doc["nodes"].as_array().ok_or("missing scene nodes")?;
    if nodes.len() > remaining {
        return Err(NODE_LIMIT.into());
    }
    let scene = doc.get("scene").map(idx).transpose()?.unwrap_or(0);
    let roots = doc["scenes"][scene]["nodes"]
        .as_array()
        .ok_or("missing scene roots")?;
    for root in roots {
        visit(nodes, idx(root)?, Transform::ID, &mut remaining, out)?;
    }
    Ok(())
}

fn visit(
    nodes: &[Value],
    id: usize,
    parent: Transform,
    remaining: &mut usize,
    out: &mut Vec<Affine>,
) -> Result<(), String> {
    *remaining = remaining.checked_sub(1).ok_or(NODE_LIMIT)?;
    let node = &nodes[id];
    let tr = parent.compose(Transform::node(node)?);
    if node.get("mesh").is_some() {
        let columns = [
            tr.direction(V(1., 0., 0.)),
            tr.direction(V::UP),
            tr.direction(V::FRONT),
            tr.point(V::ZERO),
        ];
        if columns.iter().any(|v| !v.finite()) {
            return Err("nonfinite director mesh transform".into());
        }
        out.push(columns.map(V::array));
    }
    for child in node["children"].as_array().into_iter().flatten() {
        visit(nodes, idx(child)?, tr, remaining, out)?;
    }
    Ok(())
}

// pose * inverse(base). Packed meshes can have tiny dequantization scales,
// so invert in double precision before writing column-major float32 values.
fn relative(base: Affine, pose: Affine) -> Result<Affine, String> {
    let [a, b, c, origin] = base.map(|v| v.map(f64::from));
    let [x, y, z, offset] = pose.map(|v| v.map(f64::from));
    let determinant = dot(a, cross(b, c));
    if determinant == 0. {
        return Err("director motion requires an invertible initial mesh transform".into());
    }
    let rows = [cross(b, c), cross(c, a), cross(a, b)];
    let apply = |v| {
        let [i, j, k] = rows.map(|row| dot(row, v) / determinant);
        add(add(scale(x, i), scale(y, j)), scale(z, k))
    };
    let mut result = ID;
    for column in &mut result[..3] {
        *column = apply(column.map(f64::from)).map(|v| v as f32);
    }
    result[3] = sub(offset, apply(origin)).map(|v| v as f32);
    if result.iter().flatten().any(|v| !v.is_finite()) {
        return Err("director motion exceeds float32 range".into());
    }
    Ok(result)
}
