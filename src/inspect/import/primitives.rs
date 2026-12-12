use super::super::{
    access::{idx, Document},
    math::{Transform, V},
};
use crate::model::Mesh;
use serde_json::Value;

#[derive(Default)]
pub(super) struct Budget {
    vertices: usize,
    triangles: usize,
}

impl Budget {
    pub fn read(
        &mut self,
        d: &Document,
        id: usize,
        tr: Transform,
        mesh: &mut Mesh,
    ) -> Result<(), String> {
        let src = &d.doc["meshes"][id];
        if src.get("weights").is_some() {
            return Err("unsupported mesh weights".into());
        }
        let primitives = src["primitives"]
            .as_array()
            .filter(|p| !p.is_empty())
            .ok_or("missing mesh primitives")?;
        for p in primitives {
            self.primitive(d, p, tr, mesh)?;
        }
        Ok(())
    }

    fn primitive(
        &mut self,
        d: &Document,
        p: &Value,
        tr: Transform,
        mesh: &mut Mesh,
    ) -> Result<(), String> {
        if p.get("targets").is_some() || p["extensions"].get("KHR_draco_mesh_compression").is_some()
        {
            return Err("morph targets and Draco compression are unsupported".into());
        }
        if let Some(material) = p.get("material") {
            if d.doc["materials"].get(idx(material)?).is_none() {
                return Err("material index out of bounds".into());
            }
        }
        let attrs = &p["attributes"];
        let pos = d.accessor(&attrs["POSITION"])?;
        if pos.dims != 3 || pos.count < 3 || self.vertices + pos.count > 12_000_000 {
            return Err("invalid or excessive GLB positions".into());
        }
        for (key, id) in attrs.as_object().ok_or("missing mesh attributes")? {
            let a = d.accessor(id)?;
            if a.count != pos.count
                || match key.as_str() {
                    "NORMAL" => a.dims != 3,
                    "TANGENT" => a.dims != 4,
                    k if k.starts_with("TEXCOORD_") => a.dims != 2,
                    k if k.starts_with("COLOR_") => a.dims < 3,
                    _ => false,
                }
            {
                return Err(format!("invalid attribute layout for {key}"));
            }
        }
        let list = p.get("indices").map(|i| d.accessor(i)).transpose()?;
        let n = list.as_ref().map_or(pos.count, |a| a.count);
        let mode = p.get("mode").map(idx).transpose()?.unwrap_or(4);
        let count = match mode {
            4 if n.is_multiple_of(3) => n / 3,
            5 | 6 if n >= 3 => n - 2,
            _ => return Err("expected a triangle list, strip or fan".into()),
        };
        if self.triangles + count > 12_000_000 {
            return Err("GLB triangle limit exceeded".into());
        }
        self.vertices += pos.count;
        self.triangles += count;
        let first = mesh.indices.len();
        mesh.indices.reserve(count * 3);
        for i in 0..count {
            let corners = match mode {
                4 => [3 * i, 3 * i + 1, 3 * i + 2],
                5 if i % 2 == 1 => [i + 1, i, i + 2],
                5 => [i, i + 1, i + 2],
                _ => [0, i + 1, i + 2],
            };
            for k in corners {
                let vertex = match &list {
                    Some(a) => a.index(k)?,
                    None => k as u32,
                };
                if vertex as usize >= pos.count {
                    return Err("index exceeds primitive vertex count".into());
                }
                mesh.indices.push(vertex);
            }
        }
        // Split GLB instances can share an entire attribute buffer. Keep only
        // the vertices used by this primitive when fitting shapes in Rust.
        let indices = &mut mesh.indices[first..];
        let mut remap = vec![u32::MAX; pos.count];
        for &id in indices.iter() {
            remap[id as usize] = 0;
        }
        for (i, slot) in remap.iter_mut().enumerate() {
            if *slot == u32::MAX {
                continue;
            }
            let point = tr.point(V(pos.get(i, 0), pos.get(i, 1), pos.get(i, 2)));
            if !point.finite() {
                return Err("non-finite world position".into());
            }
            *slot = mesh.positions.len() as u32;
            mesh.positions.push(point.array());
        }
        for id in indices {
            *id = remap[*id as usize];
        }
        Ok(())
    }
}
