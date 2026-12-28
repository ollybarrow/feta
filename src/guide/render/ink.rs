//! Find lines on the visible surface, without tracing tessellation diagonals.
use super::arrow::Guide;
use super::raster::{Buffer, Sample};
use super::{dot, AA, CREASE_COS, GREY, INK, PRINT};

const GREY_CREASE: u8 = 1;
const GREY_BORDER: u8 = 2;
const CREASE: u8 = 3;
const BORDER: u8 = 4;

fn stroke(buffer: &Buffer, a: Sample, b: Sample, step: [f64; 2]) -> u8 {
    let (p, q) = (
        &buffer.faces[a.face as usize],
        &buffer.faces[b.face as usize],
    );
    if p.part != q.part {
        return if p.active || q.active {
            BORDER
        } else {
            GREY_BORDER
        };
    }
    // Measure the depth jump perpendicular to the surface. Neighbouring
    // pixels on a grazing plane can be a long way apart along the view ray.
    let delta = [step[0], step[1], f64::from(a.depth - b.depth)];
    if dot(p.normal, q.normal) < CREASE_COS
        || dot(p.normal, delta).abs().min(dot(q.normal, delta).abs()) > AA as f64
    {
        if p.active {
            CREASE
        } else {
            GREY_CREASE
        }
    } else {
        0
    }
}

pub(super) fn trace(buffer: &Buffer, [w, h]: [usize; 2]) -> Vec<u8> {
    let size = (w.min(h) as f64 / 460.).clamp(0.47, 1.32);
    let mut strokes = vec![0; buffer.samples.len()];
    let stride = buffer.stride;
    for (i, &here) in buffer.samples.iter().enumerate() {
        if here.face == 0 {
            continue;
        }
        for (j, step) in [
            (i.wrapping_sub(1), [1., 0.]),
            (i.wrapping_sub(stride), [0., 1.]),
            (i + 1, [-1., 0.]),
            (i + stride, [0., -1.]),
        ] {
            let Some(&there) = buffer.samples.get(j) else {
                continue;
            };
            if there.face == here.face || (j > i && there.face != 0) {
                continue;
            }
            let style = stroke(buffer, here, there, step);
            let width = match style {
                GREY_CREASE => 0.85,
                GREY_BORDER => 1.5,
                CREASE => 1.6,
                BORDER => 2.9,
                _ => continue,
            };
            let radius = width * size * AA as f64 / 2.;
            let r = radius.ceil() as isize;
            let x = (i % stride) as isize;
            for dy in -r..=r {
                let sy = dy as f64 + step[1] * 0.5;
                for dx in -r..=r {
                    let sx = dx as f64 + step[0] * 0.5;
                    if sx * sx + sy * sy <= radius * radius
                        && (0..stride as isize).contains(&(x + dx))
                    {
                        let index = i as isize + dy * stride as isize + dx;
                        if let Some(pixel) = strokes.get_mut(index as usize) {
                            *pixel = style.max(*pixel);
                        }
                    }
                }
            }
        }
    }
    strokes
}

pub(super) fn finish(
    buffer: Buffer,
    [w, h]: [usize; 2],
    strokes: Vec<u8>,
    guides: &mut [Guide],
) -> Vec<u8> {
    const SAMPLES: usize = AA / PRINT;
    let mut print = vec![255u8; w * h * PRINT * PRINT * 3];
    let mut density = vec![0; w * h];
    for y in 0..h {
        for dy in 0..AA {
            let start = (y * AA + dy) * buffer.stride;
            for (x, row) in strokes[start..start + buffer.stride]
                .as_chunks::<AA>()
                .0
                .iter()
                .enumerate()
            {
                density[y * w + x] += row.iter().filter(|&&v| v == CREASE).count() as u16;
            }
        }
    }
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let mut block = [[[0u32; 3]; PRINT]; PRINT];
            let mut previous = usize::MAX;
            let fade = if density[i] > 0 {
                crowding(&density, [w, h], x, y)
            } else {
                0
            };
            for dy in 0..AA {
                let start = (y * AA + dy) * buffer.stride + x * AA;
                for (dx, &style) in strokes[start..start + AA].iter().enumerate() {
                    let face = &buffer.faces[buffer.samples[start + dx].face as usize];
                    if face.part != usize::MAX && face.part != previous {
                        guides[face.part].include(x, y);
                        previous = face.part;
                    }
                    let color = match style {
                        GREY_CREASE | GREY_BORDER => GREY,
                        CREASE => std::array::from_fn(|k| {
                            ((INK[k] as u32 * (100 - fade) + face.fill[k] as u32 * fade) / 100)
                                as u8
                        }),
                        BORDER => INK,
                        _ => face.fill,
                    };
                    let sums = &mut block[dy / SAMPLES][dx / SAMPLES];
                    sums[0] += color[0] as u32;
                    sums[1] += color[1] as u32;
                    sums[2] += color[2] as u32;
                }
            }
            let count = (SAMPLES * SAMPLES) as u32;
            for (dy, row) in block.into_iter().enumerate() {
                let start = ((y * PRINT + dy) * w + x) * PRINT;
                for (dx, sums) in row.into_iter().enumerate() {
                    let j = (start + dx) * 3;
                    print[j..j + 3].copy_from_slice(&sums.map(|v| ((v + count / 2) / count) as u8));
                }
            }
        }
    }
    print
}

// Blend crowded creases (e.g. threads) into the local face colour.
fn crowding(density: &[u16], [w, h]: [usize; 2], x: usize, y: usize) -> u32 {
    let mut total = 0;
    for j in y.saturating_sub(3)..(y + 4).min(h) {
        for &n in &density[j * w + x.saturating_sub(3)..j * w + (x + 4).min(w)] {
            total += n as u32;
        }
    }
    let coverage = 100 * total / (7 * 7 * AA * AA) as u32;
    coverage.saturating_sub(34).min(64)
}
