//! Lossless storage for residual indexed geometry, with an editable transform.
//! Defer inflation until generation unless input units require conversion.
use super::{indexed, math::*, Indexed, Mesh};
use base64::{engine::general_purpose::STANDARD, Engine};
use flate2::{write::ZlibEncoder, Compression, Decompress, FlushDecompress, Status};
use serde::{Deserialize, Serialize};
use std::io::Write;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshBuffer {
    pub origin: V,
    pub scale: V,
    pub offset: V,
    pub vertices: usize,
    pub indices: usize,
    pub uv: bool,
    pub colors: bool,
    pub data: String,
}

impl MeshBuffer {
    pub(crate) fn encode(m: &Mesh, origin: V) -> Result<Self, String> {
        let mut raw = Vec::new();
        // Column-major lanes keep neighbouring samples together for DEFLATE.
        fn write<const N: usize>(raw: &mut Vec<u8>, values: &[[f32; N]]) {
            for k in 0..N {
                for v in values {
                    raw.extend(v[k].to_le_bytes());
                }
            }
        }
        write(&mut raw, &m.positions);
        write(&mut raw, &m.normals);
        write(&mut raw, &m.texcoords);
        write(&mut raw, &m.colors);
        let mut prev = 0;
        for &i in &m.indices {
            raw.extend(i.wrapping_sub(prev).to_le_bytes());
            prev = i;
        }
        Ok(Self {
            origin,
            scale: [1.; 3],
            offset: [0.; 3],
            vertices: m.positions.len(),
            indices: m.indices.len(),
            uv: !m.texcoords.is_empty(),
            colors: !m.colors.is_empty(),
            data: Self::compress(&raw)?,
        })
    }

    fn compress(raw: &[u8]) -> Result<String, String> {
        let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
        z.write_all(raw).map_err(|e| e.to_string())?;
        Ok(STANDARD.encode(z.finish().map_err(|e| e.to_string())?))
    }

    fn decompress(&self) -> Result<Vec<u8>, String> {
        let n = self.vertices;
        if !(3..=indexed::MAX_VERTICES).contains(&n)
            || !(3..=indexed::MAX_INDICES).contains(&self.indices)
            || self.indices % 3 != 0
            || !self.scale.into_iter().all(valid_length)
            || !self.origin.into_iter().chain(self.offset).all(valid_coord)
        {
            return Err("invalid mesh_buffer counts or transform".into());
        }
        let stride = 6 + 2 * usize::from(self.uv) + 4 * usize::from(self.colors);
        let expected = (n * stride + self.indices) * 4;
        let compressed = STANDARD
            .decode(&self.data)
            .map_err(|_| "invalid mesh_buffer base64")?;
        let mut bytes = Vec::with_capacity(expected + 1);
        let mut z = Decompress::new(true);
        let status = z
            .decompress_vec(&compressed, &mut bytes, FlushDecompress::Finish)
            .map_err(|_| "invalid mesh_buffer data")?;
        if status != Status::StreamEnd
            || bytes.len() != expected
            || z.total_in() as usize != compressed.len()
        {
            return Err("mesh_buffer payload length mismatch".into());
        }
        Ok(bytes)
    }

    // Convert only the three position lanes. Keeping origin and offset in
    // metres and scale dimensionless makes later independent edits unambiguous.
    pub(super) fn scale_positions(&mut self, factor: f64) -> Result<(), String> {
        let mut raw = self.decompress()?;
        for word in raw[..self.vertices * 12].as_chunks_mut::<4>().0 {
            let before = f64::from(f32::from_le_bytes(*word));
            let metres = (before * factor) as f32;
            if !before.is_finite() || (before != 0. && metres == 0.) {
                return Err("mesh_buffer position outside float32 range".into());
            }
            *word = metres.to_le_bytes();
        }
        self.data = Self::compress(&raw)?;
        Ok(())
    }

    pub fn expand(&self) -> Result<Indexed, String> {
        let n = self.vertices;
        let bytes = self.decompress()?;
        let mut words = bytes.as_chunks::<4>().0.iter().copied();
        fn lanes<const N: usize>(
            words: &mut impl Iterator<Item = [u8; 4]>,
            n: usize,
        ) -> Vec<[f32; N]> {
            let mut out = vec![[0.; N]; n];
            for k in 0..N {
                for v in &mut out {
                    v[k] = f32::from_le_bytes(words.next().unwrap());
                }
            }
            out
        }
        let positions = lanes::<3>(&mut words, n)
            .into_iter()
            .map(|p| {
                std::array::from_fn(|i| {
                    self.origin[i]
                        + (f64::from(p[i]) - self.origin[i]) * self.scale[i]
                        + self.offset[i]
                })
            })
            .collect();
        let normals = lanes::<3>(&mut words, n)
            .into_iter()
            .map(|p| std::array::from_fn(|i| f64::from(p[i]) / self.scale[i]))
            .collect();
        let texcoords = self.uv.then(|| lanes(&mut words, n));
        let colors = self.colors.then(|| lanes(&mut words, n));
        let mut prev = 0u32;
        let indices = words
            .map(|w| {
                prev = prev.wrapping_add(u32::from_le_bytes(w));
                prev
            })
            .collect();
        Ok(Indexed {
            positions,
            indices,
            normals: Some(normals),
            texcoords,
            colors,
        })
    }
}
