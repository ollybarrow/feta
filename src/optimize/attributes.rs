use super::{
    clean::{face, Field, Geometry},
    streams::Streams,
};
use serde_json::{json, Value};

fn bounds(rows: &[[f32; 4]]) -> ([f32; 3], [f32; 3]) {
    let mut low = [f32::MAX; 3];
    let mut high = [f32::MIN; 3];
    for row in rows {
        for j in 0..3 {
            low[j] = low[j].min(row[j]);
            high[j] = high[j].max(row[j]);
        }
    }
    (low, high)
}

// Uniform scale preserves normals. Fall back to f32 if a thin triangle
// would disappear or flip orientation on the 16-bit grid.
fn positions(field: &mut Field, indices: &[u32], node: &mut Value) -> bool {
    // Keep the grid at or below 20 microns in local space when possible.
    // Retry thin or tiny geometry with the full 16 bits before retaining floats.
    let (lo, hi) = bounds(&field.data);
    let size = (0..3).map(|i| hi[i] - lo[i]).fold(0., f32::max);
    let levels = ((size / 0.00002).ceil() as u32).clamp(2047, 65535);
    grid(field, indices, node, levels as f32)
        || (levels < 65535 && grid(field, indices, node, 65535.))
}

fn grid(field: &mut Field, indices: &[u32], node: &mut Value, levels: f32) -> bool {
    let (lo, hi) = bounds(&field.data);
    let size = (0..3).map(|i| hi[i] - lo[i]).fold(0., f32::max);
    if size <= 0. || !size.is_finite() {
        return false;
    }
    let scale = size / levels;
    if scale == 0. {
        return false;
    }
    let mut quantized = field.data.clone();
    let mut decoded = field.data.clone();
    for (q, d) in quantized.iter_mut().zip(&mut decoded) {
        for j in 0..3 {
            q[j] = ((q[j] - lo[j]) / scale).round().clamp(0., levels);
            d[j] = q[j] * scale + lo[j];
        }
    }
    for tri in indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| field.data[i as usize]);
        let [x, y, z] = tri.map(|i| decoded[i as usize]);
        let u = face(a, b, c);
        let v = face(x, y, z);
        let dot: f64 = (0..3).map(|i| u[i] * v[i]).sum();
        if dot <= 0. || !dot.is_finite() {
            return false;
        }
    }
    node["translation"] = json!(lo);
    node["scale"] = json!([scale, scale, scale]);
    field.data = quantized;
    true
}

fn format(f: &Field, packed: bool) -> u32 {
    if !packed {
        return 5126;
    }
    match f.name.as_str() {
        "NORMAL" | "TANGENT" => 5120,
        "COLOR_0" | "TEXCOORD_0" | "TEXCOORD_1"
            if f.data.iter().flatten().all(|x| (0.0..=1.0).contains(x)) =>
        {
            if f.name == "COLOR_0" {
                5121
            } else {
                5123
            }
        }
        _ => 5126,
    }
}

fn encode(streams: &mut Streams, f: &Field, kind: u32) -> Value {
    let mut bytes = Vec::new();
    for row in &f.data {
        for &x in &row[..f.dims] {
            match kind {
                5121 => bytes.push((x * 255.).round() as u8),
                5120 => bytes.push((x * 127.).round() as i8 as u8),
                5123 => {
                    let value = if f.name == "POSITION" {
                        x
                    } else {
                        (x * 65535.).round()
                    };
                    bytes.extend_from_slice(&(value as u16).to_le_bytes());
                }
                _ => bytes.extend_from_slice(&x.to_le_bytes()),
            }
        }
        bytes.resize(bytes.len().next_multiple_of(4), 0);
    }
    let (view, offset) = streams.attributes(bytes.len() / f.data.len(), &bytes);
    let mut accessor = json!({"bufferView":view,"byteOffset":offset,"count":f.data.len(),
        "componentType":kind,"type":format!("VEC{}",f.dims)});
    if kind != 5126 && f.name != "POSITION" {
        accessor["normalized"] = json!(true);
    }
    if f.name == "POSITION" {
        let (lo, hi) = bounds(&f.data);
        accessor["min"] = json!(lo);
        accessor["max"] = json!(hi);
    }
    accessor
}

impl Geometry {
    pub fn emit(
        mut self,
        p: &mut Value,
        node: Option<&mut Value>,
        packed: bool,
        streams: &mut Streams,
        accessors: &mut Vec<Value>,
    ) -> bool {
        let wide = self.count() > u16::MAX as usize;
        let (view, off) = streams.indices(wide, &self.indices);
        p["indices"] = json!(accessors.len());
        accessors.push(
            json!({"bufferView":view,"byteOffset":off,"count":self.indices.len(),
            "type":"SCALAR","componentType":if wide{5125}else{5123}}),
        );
        let mut transform = node;
        let mut quantized = false;
        for field in &mut self.fields {
            let mut kind = format(field, packed);
            if packed && field.name == "POSITION" {
                if let Some(node) = transform.take() {
                    if positions(field, &self.indices, node) {
                        kind = 5123;
                    }
                }
            }
            quantized |= kind == 5120 || (kind == 5123 && field.name == "POSITION");
            p["attributes"][&field.name] = json!(accessors.len());
            accessors.push(encode(streams, field, kind));
        }
        quantized
    }
}
