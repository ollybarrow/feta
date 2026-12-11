//! Resolve meshopt buffer views once, independent of how many nodes use them.
use super::{idx, offset, Document};
use meshopt_rs::{index::buffer::decode_index_buffer, vertex::buffer::decode_vertex_buffer};
use serde_json::Value;

pub(super) const EXT: &str = "EXT_meshopt_compression";
const MAX_DECODED: usize = 256 << 20;

impl Document {
    pub(super) fn decode_views(&mut self) -> Result<(), String> {
        let mut remaining = MAX_DECODED;
        for (i, view) in self.doc["bufferViews"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let Some(ext) = view["extensions"].get(EXT) else {
                self.raw(view)?;
                continue;
            };
            let size = idx(&view["byteLength"])?;
            let start = offset(view)?;
            let buffer = &self.doc["buffers"][idx(&view["buffer"])?];
            let capacity = idx(&buffer["byteLength"])?;
            if start.checked_add(size).is_none_or(|end| end > capacity) {
                return Err("meshopt view exceeds its fallback buffer".into());
            }
            remaining = remaining
                .checked_sub(size)
                .ok_or("meshopt exceeds inspection limit")?;
            let source = self.raw(ext)?;
            let bytes = decode(view, ext, size, source)
                .map_err(|e| format!("meshopt buffer view {i}: {e}"))?;
            self.decoded.insert(i, bytes);
        }
        Ok(())
    }
}

fn decode(view: &Value, ext: &Value, size: usize, source: &[u8]) -> Result<Vec<u8>, String> {
    let count = idx(&ext["count"])?;
    let stride = idx(&ext["byteStride"])?;
    if count == 0
        || count.checked_mul(stride) != Some(size)
        || view
            .get("byteStride")
            .map(idx)
            .transpose()?
            .is_some_and(|s| s != stride)
    {
        return Err("inconsistent count, stride or size".into());
    }
    if ext.get("filter").is_some_and(|v| v != "NONE") {
        return Err("unsupported compression filter".into());
    }
    match (ext["mode"].as_str(), stride) {
        (Some("ATTRIBUTES"), 4) => attributes::<4>(count, source),
        (Some("ATTRIBUTES"), 8) => attributes::<8>(count, source),
        (Some("ATTRIBUTES"), 12) => attributes::<12>(count, source),
        (Some("ATTRIBUTES"), 16) => attributes::<16>(count, source),
        (Some("TRIANGLES"), 2 | 4) => triangles(count, stride, source),
        _ => Err("unsupported mode or stride".into()),
    }
}

fn attributes<const N: usize>(count: usize, source: &[u8]) -> Result<Vec<u8>, String> {
    // The v0 stream has a header, at least one byte per 64 values in
    // each lane and 32 tail bytes. Check this before allocating the output.
    if source.len() < 33 + count.div_ceil(64) * N {
        return Err("invalid attribute count or truncated stream".into());
    }
    let mut out = vec![[0u8; N]; count];
    decode_vertex_buffer(&mut out, source).map_err(|e| format!("invalid attributes: {e:?}"))?;
    Ok(out.into_flattened())
}

fn triangles(count: usize, stride: usize, source: &[u8]) -> Result<Vec<u8>, String> {
    if !count.is_multiple_of(3) || count > 36_000_000 || source.len() < 17 + count / 3 {
        return Err("invalid triangle count or truncated stream".into());
    }
    let mut indices = vec![0u32; count];
    decode_index_buffer(&mut indices, source).map_err(|e| format!("invalid triangles: {e:?}"))?;
    let mut out = Vec::with_capacity(count * stride);
    // glTF reserves the maximum value of each index component type.
    let reserved = if stride == 2 {
        u16::MAX as u32
    } else {
        u32::MAX
    };
    for index in indices {
        if index >= reserved {
            return Err("invalid index for declared component size".into());
        }
        out.extend_from_slice(&index.to_le_bytes()[..stride]);
    }
    Ok(out)
}
