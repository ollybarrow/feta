//! Compact, read-only geometry for the offline shot and motion editors.
mod motion;

use super::{framing, Document, Video, World, V};
use crate::inspect::{material::Alpha, sampling::srgb};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

impl Video {
    /// Share native framing bounds, indexed geometry and optional pose tracks.
    /// Only the storyboard is editable. Source paths and GLB extras stay private.
    pub fn director_scene(&self) -> Result<Value, String> {
        let mut scene = Self::geometry(&self.world)?;
        scene["motion"] = motion::tracks(self)?.unwrap_or_default();
        Ok(scene)
    }

    /// Keep flattened GLB instance names identical to native motion playback.
    pub(crate) fn director_rest(bytes: Vec<u8>) -> Result<Value, String> {
        Self::geometry(&World::from_doc(Document::from_bytes(bytes)?)?)
    }

    fn geometry(world: &World) -> Result<Value, String> {
        let bytes = world.verts.len() * 32 + world.tris.len() * 12;
        if bytes > 48 << 20 || world.meshes.len() > 16_384 {
            return Err("director supports 48 MiB of geometry and 16384 mesh instances".into());
        }
        let (center, half) = framing::extent(world, None)?;
        let mut parts = Vec::new();
        let mut indices = Vec::with_capacity(world.tris.len() * 12);
        // Each primitive appends its own vertices and has one material.
        let mut materials = vec![0; world.verts.len()];
        for mesh in &world.meshes {
            let start = indices.len() / 4;
            let mut lo = V(f32::INFINITY, f32::INFINITY, f32::INFINITY);
            let mut hi = -lo;
            for tri in &world.tris[mesh.triangles.clone()] {
                for i in tri.ids {
                    let p = world.verts[i as usize].p;
                    lo = lo.min(p);
                    hi = hi.max(p);
                    materials[i as usize] = tri.mat;
                    indices.extend_from_slice(&i.to_le_bytes());
                }
            }
            if !(hi + lo).finite() || !(hi - lo).finite() {
                return Err(format!("empty or invalid director mesh {:?}", mesh.name));
            }
            parts.push(json!({
                "name": mesh.name, "start": start, "count": indices.len()/4 - start,
                "center": ((lo+hi)*0.5).array(), "half": ((hi-lo)*0.5).array()
            }));
        }
        let mut scene = json!({"center": center.array(), "half": half.array()});
        scene["parts"] = Value::Array(parts);
        scene["indices"] = Value::String(STANDARD.encode(indices));
        scene["vertices"] = Value::String(vertices(world, materials));
        scene["motion"] = Value::Null;
        Ok(scene)
    }
}

fn vertices(world: &World, materials: Vec<usize>) -> String {
    // 32-byte stride: position + normal (float32), sRGB + alpha, metal + rough, padding.
    let byte = |v: f32| (255. * v).round() as u8;
    let mut data = Vec::with_capacity(world.verts.len() * 32);
    for (v, material) in world.verts.iter().zip(materials) {
        for n in v.p.array().into_iter().chain(v.n.array()) {
            data.extend_from_slice(&n.to_le_bytes());
        }
        let mat = &world.surface.materials[material];
        let tex = mat
            .base_map
            .map_or([1.; 4], |m| world.surface.color(m, v.uv));
        let color = |i: usize| mat.color[i] * v.color[i] * tex[i];
        for i in 0..3 {
            data.push(srgb(color(i) + mat.emissive[i]));
        }
        data.push(match mat.alpha {
            Alpha::Opaque => 255,
            Alpha::Mask => {
                if color(3) < mat.cutoff {
                    0
                } else {
                    255
                }
            }
            Alpha::Blend => byte(color(3)),
        });
        data.extend_from_slice(&[byte(mat.metal), byte(mat.rough), 0, 0]);
    }
    STANDARD.encode(data)
}
