use super::{
    clean::{face, Field, Geometry},
    shared::Table,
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
fn positions(field: &mut Field, indices: &[u32], node: &mut Value, compact: bool) -> bool {
    // The standard grid aims for at most 20 microns in local space.
    // Retry thin or tiny geometry with the full 16 bits before retaining floats.
    let (lo, hi) = bounds(&field.data);
    let size = (0..3).map(|i| hi[i] - lo[i]).fold(0., f32::max);
    if compact {
        // Prefer round units on an object-local grid. Keep at least 10
        // significant bits even for small parts and retry unsafe grids.
        let step = [
            0.0001, 0.00005, 0.00002, 0.00001, 0.000005, 0.000002, 0.000001,
        ]
        .into_iter()
        .find(|s| size / s >= 1024. && size / s < 65535.);
        if let Some(s) = step {
            if grid(field, indices, node, s, true) {
                return true;
            }
        }
    }
    let levels = ((size / 0.00002).ceil() as u32).clamp(2047, 65535);
    grid(field, indices, node, size / levels as f32, compact)
        || (levels < 65535 && grid(field, indices, node, size / 65535., compact))
}

fn grid(field: &mut Field, indices: &[u32], node: &mut Value, scale: f32, compact: bool) -> bool {
    let (lo, hi) = bounds(&field.data);
    let size = (0..3).map(|i| hi[i] - lo[i]).fold(0., f32::max);
    if size <= 0. || !size.is_finite() {
        return false;
    }

    if scale == 0. {
        return false;
    }
    let mut quantized = field.data.clone();
    let mut decoded = field.data.clone();
    for (q, d) in quantized.iter_mut().zip(&mut decoded) {
        for j in 0..3 {
            q[j] = ((q[j] - lo[j]) / scale).round().clamp(0., 65535.);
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
    // Serialize shortest decimals that round-trip at the GLB precision.
    let short = |x: f32| x.to_string().parse::<f64>().unwrap_or(x as f64);
    if compact {
        node["translation"] = json!(lo.map(short));
        node["scale"] = json!([scale; 3].map(short));
    } else {
        node["translation"] = json!(lo);
        node["scale"] = json!([scale, scale, scale]);
    }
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

fn encode(streams: &mut Streams, f: &Field, kind: u32, table: &mut Table) -> usize {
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

    let mut accessor = json!({"count":f.data.len(),
        "componentType":kind,"type":format!("VEC{}",f.dims)});
    if kind != 5126 && f.name != "POSITION" {
        accessor["normalized"] = json!(true);
    }
    if f.name == "POSITION" {
        let (lo, hi) = bounds(&f.data);
        if kind == 5123 {
            accessor["min"] = json!(lo.map(|x| x as u16));
            accessor["max"] = json!(hi.map(|x| x as u16));
        } else {
            accessor["min"] = json!(lo);
            accessor["max"] = json!(hi);
        }
    }
    table.field(streams, accessor, bytes.len() / f.data.len(), bytes)
}

impl Geometry {
    pub fn emit(
        mut self,
        p: &mut Value,
        node: Option<&mut Value>,
        packed: bool,
        streams: &mut Streams,
        accessors: &mut Table,
    ) -> bool {
        // An open sheet can be type, trim or a printed overlay. Keep its
        // coordinates exact to avoid quantizing glyphs into each other.
        let planar = accessors.compact
            && self.fields.iter().any(|f| {
                if f.name != "NORMAL" {
                    return false;
                }
                let mut sum = [0.; 3];
                for v in &f.data {
                    for k in 0..3 {
                        sum[k] += v[k];
                    }
                }
                sum.iter().map(|x| x * x).sum::<f32>() > 0.5 * (f.data.len() as f32).powi(2)
            });
        let wide = self.count() > u16::MAX as usize;
        p["indices"] = json!(accessors.index(streams, &self.indices, wide));
        let mut transform = node;
        let mut quantized = false;
        for field in &mut self.fields {
            let mut kind = format(field, packed);
            if packed && !planar && field.name == "POSITION" {
                if let Some(node) = transform.take() {
                    if positions(field, &self.indices, node, accessors.compact) {
                        kind = 5123;
                    }
                }
            }
            quantized |= kind == 5120 || (kind == 5123 && field.name == "POSITION");
            p["attributes"][&field.name] = json!(encode(streams, field, kind, accessors));
        }
        quantized
    }
}
