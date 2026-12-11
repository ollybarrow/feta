use meshopt_rs::{
    index::{buffer::*, IndexEncodingVersion},
    vertex::{buffer::*, VertexEncodingVersion},
};
use serde_json::{json, Value};

const EXT: &str = "EXT_meshopt_compression";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Attributes(usize),
    Triangles(usize),
    Image,
}

pub(super) struct Streams {
    compress: bool,
    views: Vec<(Kind, Vec<u8>)>,
    invalid: bool,
}

impl Streams {
    pub(super) fn new(compress: bool) -> Self {
        Self {
            compress,
            views: Vec::new(),
            invalid: false,
        }
    }

    fn group(&mut self, kind: Kind) -> (usize, &mut Vec<u8>) {
        let i = self
            .views
            .iter()
            .position(|v| v.0 == kind)
            .unwrap_or_else(|| {
                self.views.push((kind, Vec::new()));
                self.views.len() - 1
            });
        (i, &mut self.views[i].1)
    }

    pub(super) fn attributes(&mut self, stride: usize, bytes: &[u8]) -> (usize, usize) {
        self.invalid |= !matches!(stride, 4 | 8 | 12 | 16)
            || bytes.is_empty()
            || !bytes.len().is_multiple_of(stride);
        let (view, data) = self.group(Kind::Attributes(stride));
        let offset = data.len();
        data.extend_from_slice(bytes);
        (view, offset)
    }

    pub(super) fn indices(&mut self, wide: bool, indices: &[u32]) -> (usize, usize) {
        let width = if wide { 4 } else { 2 };
        let limit = if wide { u32::MAX } else { u16::MAX as u32 };
        self.invalid |= indices.is_empty()
            || !indices.len().is_multiple_of(3)
            || indices.iter().any(|&i| i >= limit);
        let (view, data) = self.group(Kind::Triangles(width));
        let offset = data.len();
        data.reserve(width * indices.len());
        for i in indices {
            data.extend_from_slice(&i.to_le_bytes()[..width]);
        }
        (view, offset)
    }

    pub(super) fn image(&mut self, bytes: &[u8]) -> usize {
        self.invalid |= bytes.is_empty();
        let i = self.views.len();
        self.views.push((Kind::Image, bytes.to_vec()));
        i
    }

    pub(super) fn finish(self, doc: &mut Value) -> Result<Vec<u8>, String> {
        if self.invalid {
            return Err("Invalid vertex stride, triangle indices or empty stream".into());
        }
        let mut bin = Vec::new();
        let mut views = Vec::new();
        let mut fallback = 0;
        for (kind, bytes) in self.views {
            let mut view = json!({"buffer":0, "byteOffset":bin.len(), "byteLength":bytes.len()});
            let (mode, stride) = match kind {
                Kind::Attributes(n) => {
                    view["target"] = json!(34962);
                    view["byteStride"] = json!(n);
                    ("ATTRIBUTES", n)
                }
                Kind::Triangles(n) => {
                    view["target"] = json!(34963);
                    ("TRIANGLES", n)
                }
                Kind::Image => ("", 0),
            };
            if self.compress && kind != Kind::Image {
                let encoded = encode(kind, &bytes)?;
                view["buffer"] = json!(1);
                view["byteOffset"] = json!(fallback);
                fallback += bytes.len().next_multiple_of(4);
                view["extensions"][EXT] = json!({
                    "buffer":0, "byteOffset":bin.len(), "byteLength":encoded.len(),
                    "byteStride":stride, "count":bytes.len()/stride, "mode":mode
                });
                bin.extend_from_slice(&encoded);
            } else {
                bin.extend_from_slice(&bytes);
            }
            bin.resize(bin.len().next_multiple_of(4), 0);
            views.push(view);
        }
        let mut buffers = vec![json!({"byteLength":bin.len()})];
        if fallback > 0 {
            buffers.push(json!({"byteLength":fallback, "extensions":{(EXT):{"fallback":true}}}));
        }
        doc["bufferViews"] = Value::Array(views);
        doc["buffers"] = Value::Array(buffers);
        Ok(bin)
    }
}

fn encode(kind: Kind, bytes: &[u8]) -> Result<Vec<u8>, String> {
    match kind {
        Kind::Attributes(4) => attributes::<4>(bytes),
        Kind::Attributes(8) => attributes::<8>(bytes),
        Kind::Attributes(12) => attributes::<12>(bytes),
        Kind::Attributes(16) => attributes::<16>(bytes),
        Kind::Triangles(2) => triangles(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&b| u16::from_le_bytes(b) as u32)
                .collect(),
        ),
        Kind::Triangles(4) => triangles(
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&b| u32::from_le_bytes(b))
                .collect(),
        ),
        _ => Err("Unsupported mesh stream".into()),
    }
}

fn attributes<const N: usize>(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let rows = bytes.as_chunks::<N>().0;
    let mut out = vec![0; encode_vertex_buffer_bound(rows.len(), N)];
    let len = encode_vertex_buffer(&mut out, rows, VertexEncodingVersion::V0)
        .ok_or("Failed to encode vertex attributes")?;
    out.truncate(len);
    let mut check = vec![[0u8; N]; rows.len()];
    decode_vertex_buffer(&mut check, &out).map_err(|e| format!("Vertex decode failed: {e:?}"))?;
    if check != rows {
        return Err("Vertex compression changed attribute data".into());
    }
    Ok(out)
}

fn triangles(indices: Vec<u32>) -> Result<Vec<u8>, String> {
    let vertices = indices.iter().copied().max().unwrap_or(0) as usize + 1;
    let mut out = vec![0; encode_index_buffer_bound(indices.len(), vertices)];
    let len = encode_index_buffer(&mut out, &indices, IndexEncodingVersion::V1)
        .ok_or("Failed to encode triangle indices")?;
    out.truncate(len);
    let mut check = vec![0u32; indices.len()];
    decode_index_buffer(&mut check, &out).map_err(|e| format!("Index decode failed: {e:?}"))?;
    // The triangle codec can rotate the starting vertex but must preserve winding.
    for (&[a, b, c], &decoded) in indices
        .as_chunks::<3>()
        .0
        .iter()
        .zip(check.as_chunks::<3>().0)
    {
        if decoded != [a, b, c] && decoded != [b, c, a] && decoded != [c, a, b] {
            return Err("Index compression changed triangle data".into());
        }
    }
    Ok(out)
}
