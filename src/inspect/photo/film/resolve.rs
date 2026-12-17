use super::{linear, srgb, Background, Pixel, V};

// Average over the portion of each sample that can see the ground. Keep
// foreground coverage independent of the blur used for the shadow catcher.
pub(super) fn ground_opacity(data: &[Pixel], w: usize, x: usize, y: usize) -> f32 {
    let r = (w / 360).clamp(3, 8);
    let h = data.len() / w;
    let mut sum = 0.;
    let mut total = 0.;
    for j in y.saturating_sub(r)..=(y + r).min(h - 1) {
        for i in x.saturating_sub(r)..=(x + r).min(w - 1) {
            let p = data[j * w + i];
            let weight = ((r + 1 - i.abs_diff(x)) * (r + 1 - j.abs_diff(y))) as f32;
            sum += p.shadow * weight;
            total += (1. - p.coverage) * weight;
        }
    }
    if total > 0. {
        (sum / total).min(1.)
    } else {
        0.
    }
}

// The backdrop is a display color. Apply it after exposure and tone mapping,
// then encode straight (unassociated) sRGB for PNG consumers.
pub(super) fn composite_pixel(
    foreground: V,
    coverage: f32,
    shadow: f32,
    background: Background,
) -> [u8; 4] {
    let (rgb, alpha) = match background {
        Background::Studio => (foreground, 255),
        Background::Solid(color) => {
            let back = V::from(color.map(linear));
            (foreground * coverage + back * (1. - coverage), 255)
        }
        Background::Transparent => {
            let total = coverage + shadow;
            let alpha = (total * 255.).round() as u8;
            if alpha == 0 {
                return [0; 4];
            }
            (foreground * (coverage / total), alpha)
        }
    };
    let [r, g, b] = rgb.array().map(srgb);
    [r, g, b, alpha]
}

// Short bilateral reconstruction. Keep sharp edges at changes of surface,
// depth and colour. Give the continuous shadow catcher a wider kernel.
pub(super) fn filter(
    data: &[Pixel],
    w: usize,
    x: usize,
    y: usize,
    scale: f32,
    samples: usize,
) -> V {
    let h = data.len() / w;
    let p = data[y * w + x];
    let floor = p.depth == 0.;
    if !floor && samples >= 64 {
        return p.color;
    }
    let r = if floor { (w / 360).clamp(3, 8) } else { 1 };
    let mut sum = V::ZERO;
    let mut total = 0.;
    for j in y.saturating_sub(r)..=(y + r).min(h - 1) {
        for i in x.saturating_sub(r)..=(x + r).min(w - 1) {
            let q = data[j * w + i];
            if floor != (q.depth == 0.) {
                continue;
            }
            let dx = i.abs_diff(x);
            let dy = j.abs_diff(y);
            let mut weight = ((r + 1 - dx) * (r + 1 - dy)) as f32;
            let delta = p.color - q.color;
            if floor {
                weight /= 1. + delta.dot(delta) * 5.;
            } else {
                if (p.depth - q.depth).abs() > 5. * scale || p.normal.dot(q.normal) < 0.96 {
                    continue;
                }
                let sigma = (0.02 + p.color.dot(p.color) * 0.25) / samples as f32;
                weight /= 1. + delta.dot(delta) / sigma;
            }
            sum = sum + q.color * weight;
            total += weight;
        }
    }
    if total > 0. {
        sum * (1. / total)
    } else {
        p.color
    }
}

// Khronos PBR Neutral in linear light.
pub(super) fn tone_map(rgb: V) -> V {
    let rgb = rgb.max(V::ZERO);
    let x = rgb.0.min(rgb.1).min(rgb.2);
    let offset = if x < 0.08 { x - 6.25 * x * x } else { 0.04 };
    let mut c = rgb - V(offset, offset, offset);
    let peak = c.0.max(c.1).max(c.2);
    if peak >= 0.76 {
        let roll = 1. - 0.24 * 0.24 / (peak - 0.52);
        let t = 1. / (1. + 0.15 * (peak - roll));
        c = c * (roll / peak * t) + V(roll, roll, roll) * (1. - t);
    }
    c
}
