mod resolve;
use super::{sample::Sequence, trace::Tracer, Camera, Image, Settings, V};
use crate::inspect::{
    sampling::{linear, srgb},
    Background,
};
use resolve::{composite_pixel, filter, ground_opacity, tone_map};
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
