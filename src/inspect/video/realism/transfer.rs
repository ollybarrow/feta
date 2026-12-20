use super::Image;
use serde_json::{json, Value};

#[cfg(test)]
mod tests;

type Pixel = [u8; 4];
type Pair = (Pixel, Pixel);
const LIMIT: f32 = 48.;

pub(super) struct Transfer {
    shifts: Vec<[f32; 3]>,
    report: Value,
}

impl Transfer {
    pub(super) fn learn(source: &Image, reference: &Image) -> Result<Self, String> {
        let ratio = (reference.w * source.h) as f64 / (reference.h * source.w) as f64;
        if !(0.97..=1.03).contains(&ratio) {
            return Err("reference aspect ratio must match the keyframe within 3%".into());
        }
        if reference.pixels.iter().any(|p| p[3] != 255) {
            return Err("expected an opaque reference".into());
        }
        let mut pairs = sample(source, reference, 1.);
        if pairs.is_empty() {
            return Err("no visible keyframe samples".into());
        }
        // Allow slight camera distance drift, without moving the output geometry.
        let mut scale = 1.;
        let mut best = error(&pairs, |p| p);
        for candidate in [0.96, 1.04, 0.92, 1.08, 0.88, 1.12] {
            let trial = sample(source, reference, candidate);
            let cost = error(&trial, |p| p);
            if cost + 0.5 < best {
                (pairs, scale, best) = (trial, candidate, cost);
            }
        }
        let alignment = correlation(&pairs);
        let samples = pairs.len();
        let mut bins = vec![vec![]; 729];
        let mut inliers = 0;
        for &(p, q) in &pairs {
            let delta: [i16; 3] = std::array::from_fn(|k| i16::from(q[k]) - i16::from(p[k]));
            if delta.iter().all(|d| d.abs() <= 96) {
                let [r, g, b, _] = p.map(|v| (v as usize + 16) / 32);
                bins[r + 9 * g + 81 * b].push(delta);
                inliers += 1;
            }
        }
        let fraction = inliers as f64 / samples as f64;
        if fraction < 0.55 || alignment < 0.30 || best > 65. {
            return Err(format!(
                "reference does not match keyframe (alignment {alignment:.2}, inliers {fraction:.1}, mean error {best:.1})"
            ));
        }
        let mut transfer = Self {
            shifts: smooth(bins),
            report: Value::Null,
        };
        let after = error(&pairs, |p| transfer.apply(p));
        transfer.report = json!({
            "samples": samples, "inliers": inliers, "inlierFraction": fraction,
            "referenceScale": scale, "alignment": alignment, "maxChannelShift": LIMIT,
            "meanAbsoluteErrorBefore": best, "meanAbsoluteErrorAfter": after
        });
        Ok(transfer)
    }

    pub(super) fn report(&self) -> Value {
        self.report.clone()
    }

    // Trilinear interpolation of residuals preserves highlights and sub-bin detail.
    pub(super) fn apply(&self, mut rgb: Pixel) -> Pixel {
        if rgb[3] == 0 {
            return rgb;
        }
        let [r, g, b, _] = rgb.map(|v| v as usize / 32);
        let i = r + 9 * g + 81 * b;
        let [x, y, z, _] = rgb.map(|v| (v % 32) as f32 / 32.);
        for (k, channel) in rgb[..3].iter_mut().enumerate() {
            let line = |j: usize| self.shifts[j][k] * (1. - x) + self.shifts[j + 1][k] * x;
            let plane = |j| line(j) * (1. - y) + line(j + 9) * y;
            let shift = plane(i) * (1. - z) + plane(i + 81) * z;
            *channel = (*channel as f32 + shift).round() as u8;
        }
        rgb
    }
}

fn sample(source: &Image, reference: &Image, scale: f64) -> Vec<Pair> {
    let step = ((source.pixels.len() as f64 / 65536.).sqrt().ceil() as usize).max(1);
    let map = |pos: usize, size: usize, target: usize| {
        let t = ((pos as f64 + 0.5) / size as f64 - 0.5) * scale + 0.5;
        ((t * target as f64) as usize).min(target - 1)
    };
    let mut pairs = Vec::new();
    for y in (0..source.h).step_by(step) {
        let row = map(y, source.h, reference.h) * reference.w;
        for x in (0..source.w).step_by(step) {
            let p = source.pixels[y * source.w + x];
            if p[3] != 0 {
                pairs.push((p, reference.pixels[row + map(x, source.w, reference.w)]));
            }
        }
    }
    pairs
}

fn error(pairs: &[Pair], apply: impl Fn(Pixel) -> Pixel) -> f64 {
    let mut sum = 0_u64;
    for &(p, q) in pairs {
        let rgb = apply(p);
        for k in 0..3 {
            sum += u64::from(rgb[k].abs_diff(q[k]));
        }
    }
    sum as f64 / (3 * pairs.len()) as f64
}

// Center each channel independently so a global color cast is not a mismatch.
fn correlation(pairs: &[Pair]) -> f64 {
    let (mut xx, mut yy, mut xy) = (0., 0., 0.);
    let n = pairs.len() as f64;
    for k in 0..3 {
        let (mut sx, mut sy) = (0., 0.);
        for &(p, q) in pairs {
            let (x, y) = (f64::from(p[k]), f64::from(q[k]));
            sx += x;
            sy += y;
            xx += x * x;
            yy += y * y;
            xy += x * y;
        }
        xx -= sx * sx / n;
        yy -= sy * sy / n;
        xy -= sx * sy / n;
    }
    if xx.max(yy) < 3. * n * 16. {
        1. // Two nearly flat swatches have no measurable spatial structure.
    } else if xx.min(yy) < n {
        0.
    } else {
        (xy / (xx * yy).sqrt()).clamp(-1., 1.)
    }
}

// Robust per-family medians suppress local reflections and stray detail.
// Blur over neighboring RGB bins and fade back to identity in unseen colors.
fn smooth(bins: Vec<Vec<[i16; 3]>>) -> Vec<[f32; 3]> {
    let coords = |i: usize| [i % 9, i / 9 % 9, i / 81].map(|v| v as f32);
    let mut sums = vec![[0_f32; 4]; bins.len()];
    for (i, mut bin) in bins.into_iter().enumerate().filter(|(_, b)| !b.is_empty()) {
        let n = bin.len();
        let median: [f32; 3] = std::array::from_fn(|k| {
            let (_, m, _) = bin.select_nth_unstable_by_key(n / 2, |d| d[k]);
            (m[k] as f32).clamp(-LIMIT, LIMIT)
        });
        let [r, g, b] = coords(i);
        for (j, sum) in sums.iter_mut().enumerate() {
            let [x, y, z] = coords(j);
            let d2 = (r - x).powi(2) + (g - y).powi(2) + (b - z).powi(2);
            let weight = (-d2).exp() * (n.min(64) as f32).sqrt();
            for k in 0..3 {
                sum[k] += weight * median[k];
            }
            sum[3] += weight;
        }
    }
    sums.into_iter()
        .map(|s| std::array::from_fn(|k| s[k] / (s[3] + 0.02)))
        .collect()
}
