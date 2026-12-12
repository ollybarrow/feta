//! Accumulate geometry in local vertex spaces, with bounded expansion across
//! all parts. Separate flat corners and UV seams survive the GLB conversion.
use super::{unit, V};
use feta::{
    model::{valid_name, Mesh},
    session::{MAX_PARTS, MAX_VERTICES},
};
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub(super) struct Corner {
    pub p: V,
    pub uv: Option<[f32; 2]>,
    pub normal: Option<V>,
}

impl Corner {
    pub fn plain(p: V) -> Self {
        Self {
            p,
            uv: None,
            normal: None,
        }
    }
}

fn bits(v: f32) -> u32 {
    if v == 0. {
        0
    } else {
        v.to_bits()
    }
}

type VertexKey = ([u32; 3], [u32; 3], [u32; 2], u32);

#[derive(Default)]
pub(super) struct Builder {
    parts: Vec<Mesh>,
    mesh: Mesh,
    entries: HashMap<VertexKey, u32>,
    vertices: usize,
    triangles: usize,
}

impl Builder {
    pub fn start(&mut self, name: &str) -> Result<(), String> {
        if !self.mesh.indices.is_empty() {
            for n in &mut self.mesh.normals {
                *n = unit(n.map(f64::from))?;
            }
            self.parts.push(std::mem::take(&mut self.mesh));
            self.entries.clear();
        }
        if !name.is_empty() && !valid_name(name) {
            return Err("invalid part name, use at most 128 UTF-8 bytes".into());
        }
        self.mesh.name = name.to_owned();
        Ok(())
    }

    pub fn triangle(&mut self, points: [Corner; 3], smoothing: u32) -> Result<(), String> {
        let mesh = &mut self.mesh;
        if self.parts.len() >= MAX_PARTS || self.triangles >= 2_000_000 {
            return Err("mesh input exceeds part or triangle limit".into());
        }
        let [a, b, c] = points.map(|p| p.p.map(f64::from));
        let face = unit(cross(sub(b, a), sub(c, a)))?;
        for Corner { p, uv, normal } in points {
            if !mesh.indices.is_empty() && uv.is_some() == mesh.texcoords.is_empty() {
                return Err("inconsistent texture coordinates within one part".into());
            }
            let group = if normal.is_some() { 0 } else { smoothing };
            let n = normal.unwrap_or(face);
            let key = (
                p.map(bits),
                if group == 0 { n.map(bits) } else { [0; 3] },
                uv.unwrap_or_default().map(bits),
                group,
            );
            let id = if let Some(&j) = self.entries.get(&key) {
                if group != 0 {
                    for (value, add) in mesh.normals[j as usize].iter_mut().zip(n) {
                        *value += add;
                    }
                }
                j
            } else {
                if self.vertices >= MAX_VERTICES {
                    return Err("mesh input exceeds native vertex limit".into());
                }
                self.vertices += 1;
                let j = mesh.positions.len() as u32;
                self.entries.insert(key, j);
                mesh.positions.push(p);
                mesh.normals.push(n);
                if let Some(uv) = uv {
                    mesh.texcoords.push(uv);
                }
                j
            };
            mesh.indices.push(id);
        }
        self.triangles += 1;
        Ok(())
    }

    pub fn finish(mut self) -> Result<Vec<Mesh>, String> {
        self.start("")?;
        if self.parts.is_empty() {
            return Err("mesh input has no triangles".into());
        }
        let color = feta::model::parse_color(None)?;
        for (i, m) in self.parts.iter_mut().enumerate() {
            if m.name.is_empty() {
                m.name = format!("part_{:04}", i + 1);
            }
            m.color = color;
        }
        Ok(self.parts)
    }
}

pub(super) fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}
pub(super) fn cross([x, y, z]: [f64; 3], [a, b, c]: [f64; 3]) -> [f64; 3] {
    [y * c - z * b, z * a - x * c, x * b - y * a]
}
