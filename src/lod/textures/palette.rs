use super::{BitDepth, ColorType, Compression, Encoder, FilterType, Image};
use std::collections::HashMap;

#[derive(Default)]
struct Bucket {
    rgb: [u32; 3],
    count: u32,
    alpha: u8,
}

/// Construct one palette entry per occupied RGB cell and exact alpha value.
/// A unit step groups only identical colors. The cell mean minimizes squared
/// channel error, without spatial filtering or a change to the texture grid.
pub(super) fn encode(img: &Image, step: u8) -> Result<Option<Vec<u8>>, String> {
    let mut by_color = HashMap::new();
    let mut colors = Vec::<Bucket>::new();
    let mut pixels = Vec::with_capacity((img.width * img.height) as usize);
    for p in img.data.chunks_exact(img.color.samples()) {
        let (rgb, alpha) = match p {
            [x] => ([*x; 3], 255),
            [x, a] => ([*x; 3], *a),
            [r, g, b] => ([*r, *g, *b], 255),
            [r, g, b, a] => ([*r, *g, *b], *a),
            _ => return Err("unexpected PNG channel count".into()),
        };
        let key = (rgb.map(|x| x / step), alpha);
        let index = *by_color.entry(key).or_insert_with(|| {
            colors.push(Bucket {
                alpha,
                ..Default::default()
            });
            colors.len() - 1
        });
        if index >= 256 {
            return Ok(None);
        }
        let cell = &mut colors[index];
        for (sum, x) in cell.rgb.iter_mut().zip(rgb) {
            *sum += u32::from(x);
        }
        cell.count += 1;
        pixels.push(index as u8);
    }
    let mut palette = Vec::new();
    let mut alpha = Vec::new();
    for c in &colors {
        palette.extend(c.rgb.map(|x| ((x + c.count / 2) / c.count) as u8));
        alpha.push(c.alpha);
    }
    let bits = match colors.len() {
        1..=2 => BitDepth::One,
        3..=4 => BitDepth::Two,
        5..=16 => BitDepth::Four,
        _ => BitDepth::Eight,
    };
    if bits != BitDepth::Eight {
        // Scanline padding starts afresh for each non-byte-aligned row.
        let n = 8 / bits as usize;
        let mut write = 0;
        for row in 0..img.height as usize {
            let start = row * img.width as usize;
            for x in (0..img.width as usize).step_by(n) {
                let mut packed = 0;
                for j in 0..n.min(img.width as usize - x) {
                    packed |= pixels[start + x + j] << ((n - 1 - j) * bits as usize);
                }
                pixels[write] = packed;
                write += 1;
            }
        }
        pixels.truncate(write);
    }
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, img.width, img.height);
    encoder.set_color(ColorType::Indexed);
    encoder.set_palette(palette);
    if alpha.iter().any(|&a| a < 255) {
        encoder.set_trns(alpha);
    }
    encoder.set_depth(bits);
    encoder.set_filter(FilterType::NoFilter);
    encoder.set_compression(Compression::Best);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&pixels)
        .map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(Some(out))
}
