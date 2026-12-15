use super::{sample::Sequence, trace::Tracer, Camera, Image, Settings, V};
use crate::inspect::{
    sampling::{linear, srgb},
    Background,
};
use std::{sync::Mutex, thread};

#[derive(Default, Copy, Clone)]
struct Pixel {
    color: V,
    normal: V,
    depth: f32,
    coverage: f32,
    shadow: f32,
}

fn rows<T: Send>(data: &mut [T], w: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let jobs = Mutex::new(data.chunks_mut(w).enumerate());
    let workers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(64);
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let item = jobs.lock().unwrap().next();
                match item {
                    Some((y, r)) => f(y, r),
                    None => break,
                }
            });
        }
    });
}

pub(super) fn render(
    camera: Camera,
    scene: &Tracer,
    opts: &Settings,
    size: f32,
    center: V,
) -> Image {
    let [w, h] = opts.size;
    let mut data = vec![Pixel::default(); w * h];
    let inv = 1. / opts.samples as f32;
    let composite = opts.background != Background::Studio;
    let scale = camera.width / w as f32;
    let f = opts
        .fov
        .map(|v| camera.width * 0.5 / (v.to_radians() * 0.5).tan());
    let origin = camera.focus
        + camera.toward
            * f.unwrap_or_else(|| (camera.focus - center).dot(camera.toward).abs() + size * 2.);
    rows(&mut data, w, |y, row| {
        for (x, p) in row.iter_mut().enumerate() {
            let mut hits = 0;
            let mut floor = 0.;
            let u = x as f32 / w as f32 - 0.5;
            let v = y as f32 / h as f32 - 0.5;
            let back = V(1.03, 1.01, 0.96) * (1.1 - 0.44 * v - 0.72 * (u * u + v * v));
            for i in 0..opts.samples {
                let mut seq = Sequence::new(y * w + x, i);
                let dx = (x as f32 + seq.value() - w as f32 * 0.5) * scale;
                let dy = (h as f32 * 0.5 - y as f32 - seq.value()) * scale;
                let offset = camera.right * dx + camera.up * dy;
                let (o, d) = match f {
                    Some(f) => (origin, (offset - camera.toward * f).unit()),
                    None => (origin + offset, -camera.toward),
                };
                let sample = scene.primary(o, d, opts.bounces, &mut seq, composite);
                if sample.coverage > 0. {
                    p.color = p.color + sample.color;
                    p.normal = p.normal + sample.normal;
                    p.depth += sample.distance;
                    p.coverage += sample.coverage;
                    hits += 1;
                }
                if sample.coverage < 1. && (!composite || opts.keep_shadow) {
                    let light = scene.ground(o, d, &mut seq);
                    if composite {
                        p.shadow += (1. - light) * (1. - sample.coverage);
                    } else {
                        floor += light;
                    }
                }
            }
            if !composite {
                p.color = (p.color + back * floor) * inv;
            } else {
                // Reconstruct foreground radiance only. Mixing the sweep into
                // edge samples here would bake a bright fringe into the PNG.
                if p.coverage > 0. {
                    p.color = p.color * (1. / p.coverage);
                }
                p.coverage = (p.coverage * inv).min(1.);
                p.shadow *= inv;
            }
            if hits > 0 {
                p.depth /= hits as f32;
                p.normal = p.normal.unit();
            }
        }
    });
    let mut output = Image::new(w, h, [0, 0, 0, 255]);
    let ev = opts.exposure.exp2();
    rows(&mut output.pixels, w, |y, row| {
        for (x, p) in row.iter_mut().enumerate() {
            let coverage = data[y * w + x].coverage;
            if composite && coverage == 0. && !opts.keep_shadow {
                *p = opts.background.rgba([0; 4]);
                continue;
            }
            let foreground = if !composite || coverage > 0. {
                tone_map(filter(&data, w, x, y, scale, opts.samples) * ev)
            } else {
                V::ZERO
            };
            let shadow = if opts.keep_shadow && coverage < 1. {
                ground_opacity(&data, w, x, y) * (1. - coverage)
            } else {
                0.
            };
            *p = composite_pixel(foreground, coverage, shadow, opts.background);
        }
    });
    output
}

// Average over the portion of each sample that can see the ground. Keep
// foreground coverage independent of the blur used for the shadow catcher.
fn ground_opacity(data: &[Pixel], w: usize, x: usize, y: usize) -> f32 {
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
fn composite_pixel(foreground: V, coverage: f32, shadow: f32, background: Background) -> [u8; 4] {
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
fn filter(data: &[Pixel], w: usize, x: usize, y: usize, scale: f32, samples: usize) -> V {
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
fn tone_map(rgb: V) -> V {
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
