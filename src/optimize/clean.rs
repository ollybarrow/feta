//! Remove exact redundancy within a primitive. Discontinuities in any
//! attribute (UV seams, hard normals, colors) are distinct vertices.
use crate::inspect::access::Document;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub(super) struct Field {
    pub name: String,
    pub dims: usize,
    pub data: Vec<[f32; 4]>,
}

pub(super) struct Geometry {
    pub fields: Vec<Field>,
    pub indices: Vec<u32>,
}

pub(super) fn face(a: [f32; 4], b: [f32; 4], c: [f32; 4]) -> [f64; 3] {
    let x = |i: usize| f64::from(b[i]) - f64::from(a[i]);
    let y = |i: usize| f64::from(c[i]) - f64::from(a[i]);
    [
        x(1) * y(2) - x(2) * y(1),
        x(2) * y(0) - x(0) * y(2),
        x(0) * y(1) - x(1) * y(0),
    ]
}

impl Geometry {
    pub fn read(doc: &Document, p: &Value) -> Result<Self, String> {
        if p.get("targets").is_some()
            || p.get("extensions").is_some()
            || p.get("mode").is_some_and(|m| m != 4)
        {
            return Err("optimize needs static, uncompressed triangle primitives".into());
        }
        let attrs = p["attributes"]
            .as_object()
            .ok_or("expected primitive attributes")?;
        let n = doc.accessor(&p["attributes"]["POSITION"])?.count;
        if n > 1_000_000 {
            return Err("too many vertices for one primitive".into());
        }
        let mut fields = Vec::new();
        for (key, id) in attrs {
            let a = doc.accessor(id)?;
            let valid = match key.as_str() {
                "NORMAL" | "POSITION" => a.dims == 3,
                "TANGENT" => a.dims == 4,
                "COLOR_0" => matches!(a.dims, 3 | 4),
                "TEXCOORD_0" | "TEXCOORD_1" => a.dims == 2,
                _ => false,
            };
            if !valid || a.count != n {
                return Err(format!("unsupported attribute layout: {key}"));
            }
            let mut data = vec![[0.; 4]; n];
            for (i, row) in data.iter_mut().enumerate() {
                for (j, item) in row[..a.dims].iter_mut().enumerate() {
                    *item = a.get(i, j);
                    if !item.is_finite() {
                        return Err(format!("nonfinite {key}"));
                    }
                }
            }
            fields.push(Field {
                name: key.clone(),
                dims: a.dims,
                data,
            });
        }
        let indices = if let Some(id) = p.get("indices") {
            let a = doc.accessor(id)?;
            if a.count > 6_000_000 {
                return Err("too many indices".into());
            }
            (0..a.count)
                .map(|i| a.index(i))
                .collect::<Result<Vec<_>, _>>()?
        } else {
            (0..n as u32).collect()
        };
        if indices.len() % 3 != 0 || indices.iter().any(|&i| i as usize >= n) {
            return Err("invalid triangle index list".into());
        }
        Ok(Self { fields, indices })
    }

    // In the delivery copy, discard only UV channels that the material
    // cannot sample. Weld first so a seam can never become a duplicate face.
    pub fn trim_uvs(&mut self, p: &mut Value, material: &Value) {
        let pbr = &material["pbrMetallicRoughness"];
        let coat = &material["extensions"]["KHR_materials_clearcoat"];
        let textures = [
            &coat["clearcoatTexture"],
            &coat["clearcoatRoughnessTexture"],
            &coat["clearcoatNormalTexture"],
            &material["normalTexture"],
            &material["occlusionTexture"],
            &material["emissiveTexture"],
            &pbr["baseColorTexture"],
            &pbr["metallicRoughnessTexture"],
        ];
        // UV sets must stay consecutively numbered starting at zero.
        for (channel, name) in ["TEXCOORD_0", "TEXCOORD_1"].iter().enumerate() {
            if textures.iter().any(|tex| {
                !tex.is_null() && tex["texCoord"].as_u64().unwrap_or(0) >= channel as u64
            }) {
                continue;
            }
            self.fields.retain(|f| f.name != *name);
            if let Some(attrs) = p["attributes"].as_object_mut() {
                attrs.remove(*name);
            }
        }
    }

    pub fn count(&self) -> usize {
        self.fields[0].data.len()
    }

    pub fn clean(&mut self, opaque: bool) -> Result<(), String> {
        let mut keys = HashMap::new();
        let mut weld = Vec::with_capacity(self.count());
        for i in 0..self.count() {
            let key: Vec<u32> = self
                .fields
                .iter()
                .flat_map(|f| f.data[i][..f.dims].iter())
                .map(|&x| if x == 0. { 0 } else { x.to_bits() })
                .collect();
            weld.push(*keys.entry(key).or_insert(i as u32));
        }
        let pos = &self
            .fields
            .iter()
            .find(|f| f.name == "POSITION")
            .unwrap()
            .data;
        let mut unique = HashSet::new();
        let mut clean = Vec::with_capacity(self.indices.len());
        for tri in self.indices.as_chunks::<3>().0 {
            let t = tri.map(|i| weld[i as usize]);
            let [a, b, c] = t.map(|i| pos[i as usize]);
            if face(a, b, c) == [0.; 3] {
                continue;
            }
            let [i, j, k] = t;
            // A reversal is a different face. Do not remove intentional backs.
            // Alpha blending depends on both order and multiplicity.
            if !opaque || unique.insert(t.min([j, k, i]).min([k, i, j])) {
                clean.extend(t);
            }
        }
        if clean.is_empty() {
            return Err("cleanup would erase an entire primitive".into());
        }
        if opaque {
            self.indices.resize(clean.len(), 0);
            meshopt_rs::vertex::cache::optimize_vertex_cache(&mut self.indices, &clean, weld.len());
        } else {
            self.indices = clean;
        }
        let mut order = Vec::new();
        let mut remap = vec![u32::MAX; self.count()];
        for i in &mut self.indices {
            let slot = &mut remap[*i as usize];
            if *slot == u32::MAX {
                *slot = order.len() as u32;
                order.push(*i as usize);
            }
            *i = *slot;
        }
        for f in &mut self.fields {
            f.data = order.iter().map(|&i| f.data[i]).collect();
        }
        Ok(())
    }
}
