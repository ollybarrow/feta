use super::{float, unit};
use serde_json::{json, Value};

/// Reuse the same document and borrow each key stream for the whole clip.
pub(crate) struct Sampler<'a> {
    pub(super) doc: Value,
    pub(super) bin: &'a [u8],
    pub(super) times: Vec<f32>,
    pub(super) curves: Vec<Curve<'a>>,
}

pub(super) struct Curve<'a> {
    pub(super) node: usize,
    pub(super) path: String,
    pub(super) values: &'a [u8],
    pub(super) n: usize,
}

impl Sampler<'_> {
    pub(crate) fn at(&mut self, seconds: f64) -> Result<&Value, String> {
        debug_assert!(seconds.is_finite() && seconds >= 0.);
        let times = &self.times;
        let end = times.partition_point(|&t| f64::from(t) < seconds);
        let a = end.saturating_sub(1);
        let b = end.min(times.len() - 1);
        let mix = if a == b {
            0.
        } else {
            (seconds - f64::from(times[a])) / (f64::from(times[b]) - f64::from(times[a]))
        };
        for curve in &self.curves {
            let (node, path, values, n) = (curve.node, curve.path.as_str(), curve.values, curve.n);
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
            let target = self.doc["nodes"]
                .get_mut(node)
                .and_then(Value::as_object_mut)
                .filter(|t| !t.contains_key("matrix"))
                .ok_or("missing TRS target")?;
            target.insert(path.into(), result);
        }
        Ok(&self.doc)
    }
}

pub(crate) fn slerp(a: [f64; 4], mut b: [f64; 4], t: f64) -> [f64; 4] {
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
