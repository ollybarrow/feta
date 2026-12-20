use super::{open, save, timeline, unit};
use crate::inspect::access::idx;
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Evaluate a single clip produced by `encode`, clamping to its endpoints.
/// Return a static GLB for the same native render, bounds and audit tools.
pub fn pose(bytes: &[u8], seconds: f64) -> Result<Vec<u8>, String> {
    Ok(sample_pose(bytes, seconds, false)?.0)
}

/// Read duration from the validated sample times, never accessor hints.
pub(crate) fn first_pose(bytes: &[u8]) -> Result<(Vec<u8>, f64), String> {
    sample_pose(bytes, 0., true)
}

fn sample_pose(bytes: &[u8], seconds: f64, preflight: bool) -> Result<(Vec<u8>, f64), String> {
    if !seconds.is_finite() || seconds < 0. {
        return Err("expected a nonnegative time in seconds".into());
    }
    let (mut doc, bin) = open(bytes)?;
    let animations = doc
        .as_object_mut()
        .and_then(|d| d.remove("animations"))
        .ok_or("missing clip")?;
    let [clip] = animations.as_array().map(Vec::as_slice).unwrap_or_default() else {
        return Err("expected one Feta animation".into());
    };
    let channels = clip["channels"]
        .as_array()
        .ok_or("missing animation channels")?;
    let samplers = clip["samplers"]
        .as_array()
        .ok_or("missing animation samplers")?;
    if channels.is_empty() || channels.len() != samplers.len() {
        return Err("expected one sampler per channel".into());
    }

    // Generated clips append one shared timeline and one packed float stream
    // per channel. Check that complete suffix before removing it from the pose.
    let count = channels.len() + 1;
    let first = |key: &str| {
        doc[key]
            .as_array()
            .and_then(|v| v.len().checked_sub(count))
            .ok_or("incomplete animation streams")
    };
    let input = first("accessors")?;
    let view = first("bufferViews")?;
    let start = idx(&doc["bufferViews"][view]["byteOffset"])?;
    let mut streams = Streams {
        data: bin,
        id: input,
        view,
        offset: start,
    };
    let data = streams.next(&doc, "SCALAR", 1)?;
    let times: Vec<_> = data.chunks_exact(4).map(float).collect();
    timeline(&times)?;
    let end = times.partition_point(|&t| f64::from(t) < seconds);
    let a = end.saturating_sub(1);
    let b = end.min(times.len() - 1);
    let mix = if a == b {
        0.
    } else {
        (seconds - f64::from(times[a])) / (f64::from(times[b]) - f64::from(times[a]))
    };
    let mut seen = BTreeSet::new();
    for (i, (ch, sampler)) in channels.iter().zip(samplers).enumerate() {
        if ch["sampler"] != i
            || sampler["interpolation"] != "LINEAR"
            || sampler["input"] != input
            || sampler["output"] != streams.id
        {
            return Err("expected Feta LINEAR animation streams".into());
        }
        let node = idx(&ch["target"]["node"])?;
        let path = ch["target"]["path"]
            .as_str()
            .ok_or("invalid animation path")?;
        if !seen.insert((node, path)) {
            return Err("duplicate animation channel".into());
        }
        let (kind, n) = match path {
            "translation" | "scale" => ("VEC3", 3),
            "rotation" => ("VEC4", 4),
            _ => return Err("unsupported animation target".into()),
        };
        let values = streams.next(&doc, kind, n)?;
        if values.len() / (4 * n) != times.len() {
            return Err("animation key count mismatch".into());
        }
        // Reject invalid future keys before a film starts encoding or requests
        // a paid edit. Single-pose inspection still reads only the needed pair.
        if preflight {
            for key in values.chunks_exact(4 * n) {
                if n == 4 {
                    unit(std::array::from_fn(|i| f64::from(float(&key[4 * i..]))))?;
                } else if key
                    .chunks_exact(4)
                    .map(float)
                    .any(|v| !v.is_finite() || (path == "scale" && v <= 0.))
                {
                    return Err("invalid animation value".into());
                }
            }
        }
        let component = |frame, axis| f64::from(float(&values[4 * (frame * n + axis)..]));
        let result = if n == 4 {
            let q = |frame| unit(std::array::from_fn(|axis| component(frame, axis)));
            json!(slerp(q(a)?, q(b)?, mix))
        } else {
            let xyz: [f64; 3] =
                std::array::from_fn(|j| (1. - mix) * component(a, j) + mix * component(b, j));
            if xyz
                .iter()
                .any(|&v| !v.is_finite() || (path == "scale" && v <= 0.))
            {
                return Err("invalid animation value".into());
            }
            json!(xyz)
        };
        let target = doc["nodes"]
            .get_mut(node)
            .and_then(Value::as_object_mut)
            .filter(|t| !t.contains_key("matrix"))
            .ok_or("missing TRS target")?;
        target.insert(path.into(), result);
    }
    if streams.offset != bin.len() {
        return Err("invalid animation suffix".into());
    }
    doc["accessors"].as_array_mut().unwrap().truncate(input);
    doc["bufferViews"].as_array_mut().unwrap().truncate(view);
    Ok((save(doc, &bin[..start])?, f64::from(times[times.len() - 1])))
}

struct Streams<'a> {
    data: &'a [u8],
    id: usize,
    view: usize,
    offset: usize,
}

impl<'a> Streams<'a> {
    fn next(&mut self, doc: &Value, kind: &str, width: usize) -> Result<&'a [u8], String> {
        let a = &doc["accessors"][self.id];
        let v = &doc["bufferViews"][self.view];
        let len = idx(&v["byteLength"])?;
        if a["type"] != kind
            || a["componentType"] != 5126
            || a["bufferView"] != self.view
            || a.get("sparse").is_some()
            || a.get("byteOffset").is_some()
            || v["buffer"] != 0
            || v["byteOffset"] != self.offset
            || v.get("byteStride").is_some()
            || idx(&a["count"])?.checked_mul(4 * width) != Some(len)
        {
            return Err("expected contiguous animation floats".into());
        }
        let bytes = self
            .data
            .get(self.offset..)
            .and_then(|s| s.get(..len))
            .ok_or("animation data exceeds buffer")?;
        self.offset += len;
        self.id += 1;
        self.view += 1;
        Ok(bytes)
    }
}

fn float(bytes: &[u8]) -> f32 {
    f32::from_le_bytes(*bytes.first_chunk().unwrap())
}

fn slerp(a: [f64; 4], mut b: [f64; 4], t: f64) -> [f64; 4] {
    let mut dot = a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    if dot < 0. {
        dot = -dot;
        b = b.map(|x| -x);
    }
    let theta = dot.min(1.).acos();
    let weight = |u: f64| {
        if theta < 1e-8 {
            u
        } else {
            (u * theta).sin() / theta.sin()
        }
    };
    let (x, y) = (weight(1. - t), weight(t));
    std::array::from_fn(|j| x * a[j] + y * b[j])
}
