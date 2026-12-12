mod meshopt;
#[cfg(test)]
mod tests;

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use std::{collections::HashMap, path::Path};

pub(crate) fn idx(v: &Value) -> Result<usize, String> {
    v.as_u64()
        .and_then(|n| n.try_into().ok())
        .ok_or("expected unsigned GLB index".into())
}
fn offset(v: &Value) -> Result<usize, String> {
    v.get("byteOffset").map_or(Ok(0), idx)
}
pub(super) fn data_uri(uri: &str) -> Result<Vec<u8>, String> {
    let (type_, body) = uri.split_once(',').ok_or("invalid embedded URI")?;
    if !type_.starts_with("data:") || !type_.ends_with(";base64") {
        return Err("only embedded base64 data URIs are supported".into());
    }
    STANDARD.decode(body).map_err(|e| e.to_string())
}
pub(crate) struct Document {
    pub doc: Value,
    buffers: Vec<Vec<u8>>,
    decoded: HashMap<usize, Vec<u8>>,
}
impl Document {
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        Self::from_bytes(bytes)
    }
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, String> {
        let u = |bytes: &[u8], i| {
            bytes
                .get(i..)
                .and_then(|s| s.first_chunk())
                .map(|b| u32::from_le_bytes(*b) as usize)
                .ok_or("truncated GLB")
        };
        if bytes.get(..4) != Some(b"glTF")
            || u(&bytes, 4)? != 2
            || u(&bytes, 8)? != bytes.len()
            || bytes.get(16..20) != Some(b"JSON")
        {
            return Err("expected a GLB 2.0 with JSON chunk".into());
        }
        let (json, bin) = bytes[20..]
            .split_at_checked(u(&bytes, 12)?)
            .ok_or("invalid GLB JSON length")?;
        let doc: Value = serde_json::from_slice(json).map_err(|e| e.to_string())?;
        let mut buffers = Vec::new();
        let meshopt_required = doc["extensionsRequired"]
            .as_array()
            .is_some_and(|ext| ext.iter().any(|s| s == meshopt::EXT));
        for (i, b) in doc["buffers"]
            .as_array()
            .ok_or("missing buffers")?
            .iter()
            .enumerate()
        {
            let size = idx(&b["byteLength"])?;
            let mut data = if let Some(uri) = b.get("uri") {
                data_uri(uri.as_str().ok_or("invalid buffer URI")?)?
            } else if i == 0 && bin.get(4..8) == Some(b"BIN\0") {
                bin[8..]
                    .get(..u(bin, 0)?)
                    .ok_or("invalid GLB BIN chunk length")?
                    .to_vec()
            } else if i > 0 && meshopt_required {
                // A URI-less fallback declares address space only.
                buffers.push(Vec::new());
                continue;
            } else {
                return Err("missing GLB BIN chunk".into());
            };
            if data.len() < size {
                return Err("buffer is truncated".into());
            }
            data.truncate(size);
            buffers.push(data);
        }
        drop(bytes);
        let mut glb = Self {
            doc,
            buffers,
            decoded: HashMap::new(),
        };
        glb.decode_views()?;
        Ok(glb)
    }
    pub fn view(&self, i: usize) -> Result<&[u8], String> {
        if let Some(bytes) = self.decoded.get(&i) {
            return Ok(bytes);
        }
        self.raw(&self.doc["bufferViews"][i])
    }
    fn raw(&self, v: &Value) -> Result<&[u8], String> {
        let start = offset(v)?;
        let n = idx(&v["byteLength"])?;
        self.buffers
            .get(idx(&v["buffer"])?)
            .and_then(|b| b.get(start..start.checked_add(n)?))
            .ok_or("invalid GLB buffer view range".into())
    }
    pub fn accessor(&self, id: &Value) -> Result<Accessor<'_>, String> {
        let a = &self.doc["accessors"][idx(id)?];
        if a.get("sparse").is_some() {
            return Err("sparse GLB accessors are unsupported".into());
        }
        let i = idx(&a["bufferView"])?;
        let data = self
            .view(i)?
            .get(offset(a)?..)
            .ok_or("invalid accessor offset")?;
        let kind = idx(&a["componentType"])?;
        let unit = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err("unknown GLB component type".into()),
        };
        let dims = match a["type"].as_str() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            _ => return Err("unsupported GLB attribute type".into()),
        };
        let stride = self.doc["bufferViews"][i]
            .get("byteStride")
            .map(idx)
            .transpose()?
            .unwrap_or(unit * dims);
        let count = idx(&a["count"])?;
        if stride < unit * dims
            || count == 0
            || (count - 1)
                .checked_mul(stride)
                .and_then(|n| n.checked_add(unit * dims))
                .is_none_or(|n| n > data.len())
        {
            return Err("GLB accessor exceeds its buffer view".into());
        }
        Ok(Accessor {
            data,
            unit,
            kind,
            stride,
            count,
            dims,
            norm: a["normalized"].as_bool().unwrap_or(false),
        })
    }
}
pub(crate) struct Accessor<'a> {
    data: &'a [u8],
    unit: usize,
    kind: usize,
    stride: usize,
    pub count: usize,
    pub dims: usize,
    norm: bool,
}
impl Accessor<'_> {
    pub fn get(&self, i: usize, k: usize) -> f32 {
        let p = &self.data[i * self.stride + k * self.unit..];
        match self.kind {
            5120 => (p[0] as i8 as f32 / if self.norm { 127. } else { 1. }).max(if self.norm {
                -1.
            } else {
                -128.
            }),
            5121 => p[0] as f32 / if self.norm { 255. } else { 1. },
            5122 => (i16::from_le_bytes(p[..2].try_into().unwrap()) as f32
                / if self.norm { 32767. } else { 1. })
            .max(if self.norm { -1. } else { -32768. }),
            5123 => {
                u16::from_le_bytes(p[..2].try_into().unwrap()) as f32
                    / if self.norm { 65535. } else { 1. }
            }
            5125 => u32::from_le_bytes(p[..4].try_into().unwrap()) as f32,
            _ => f32::from_le_bytes(p[..4].try_into().unwrap()),
        }
    }
    pub fn index(&self, i: usize) -> Result<u32, String> {
        let p = &self.data[i * self.stride..];
        if self.dims != 1 {
            return Err("indices must be scalar".into());
        }
        match self.kind {
            5121 => Ok(p[0] as u32),
            5123 => Ok(u16::from_le_bytes(p[..2].try_into().unwrap()) as u32),
            5125 => Ok(u32::from_le_bytes(p[..4].try_into().unwrap())),
            _ => Err("invalid index component type".into()),
        }
    }
}
