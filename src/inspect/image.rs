use super::sampling::{linear, srgb};
use std::{
    fs::File,
    io::{BufWriter, Cursor},
    path::Path,
};

/// Straight-alpha source over destination, with color arithmetic in linear light.
/// Use the source's unquantized material opacity until writing the output pixel.
pub(super) fn over(back: [u8; 4], mut front: [u8; 4], alpha: f32) -> [u8; 4] {
    if alpha <= 0. {
        return back;
    }
    let behind = (1. - alpha) * (back[3] as f32 / 255.);
    let opacity = alpha + behind;
    if behind > 0. {
        for (v, bg) in front[..3].iter_mut().zip(back) {
            *v = srgb((linear(bg) * behind + linear(*v) * alpha) / opacity);
        }
    }
    front[3] = (255. * opacity).round() as u8;
    front
}

pub(crate) struct Image {
    pub w: usize,
    pub h: usize,
    pub pixels: Vec<[u8; 4]>,
}
impl Image {
    pub fn new(w: usize, h: usize, color: [u8; 4]) -> Self {
        Self {
            w,
            h,
            pixels: vec![color; w * h],
        }
    }
    pub fn decode(data: &[u8]) -> Result<Self, String> {
        if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            let mut decoder = png::Decoder::new(Cursor::new(data));
            decoder
                .set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
            let mut r = decoder.read_info().map_err(|e| e.to_string())?;
            let (w, h) = (r.info().width as usize, r.info().height as usize);
            bounds(w, h)?;
            let mut out = vec![0; r.output_buffer_size()];
            let info = r.next_frame(&mut out).map_err(|e| e.to_string())?;
            return Self::channels(w, h, &out[..info.buffer_size()], info.color_type.samples());
        }
        if data.starts_with(&[0xff, 0xd8]) {
            let mut d = jpeg_decoder::Decoder::new(Cursor::new(data));
            d.read_info().map_err(|e| e.to_string())?;
            let i = d.info().ok_or("missing JPEG metadata")?;
            let (w, h) = (i.width as usize, i.height as usize);
            bounds(w, h)?;
            let c = match i.pixel_format {
                jpeg_decoder::PixelFormat::RGB24 => 3,
                jpeg_decoder::PixelFormat::L8 => 1,
                _ => return Err("unsupported JPEG color format".into()),
            };
            return Self::channels(w, h, &d.decode().map_err(|e| e.to_string())?, c);
        }
        Err("expected a PNG or JPEG image".into())
    }
    fn channels(w: usize, h: usize, data: &[u8], c: usize) -> Result<Self, String> {
        if !(1..=4).contains(&c) || data.len() != w * h * c {
            return Err("invalid decoded image".into());
        }
        let pixels = data
            .chunks_exact(c)
            .map(|p| match p {
                [v] => [*v, *v, *v, 255],
                [v, a] => [*v, *v, *v, *a],
                [r, g, b] => [*r, *g, *b, 255],
                _ => [p[0], p[1], p[2], p[3]],
            })
            .collect();
        Ok(Self { w, h, pixels })
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.save_png(path, false)
    }
    pub fn save_png(&self, path: &Path, alpha: bool) -> Result<(), String> {
        let out = BufWriter::new(File::create(path).map_err(|e| e.to_string())?);
        self.encode_png(out, alpha)
    }
    pub fn encode_png(&self, out: impl std::io::Write, alpha: bool) -> Result<(), String> {
        let mut enc = png::Encoder::new(out, self.w as u32, self.h as u32);
        enc.set_color(if alpha {
            png::ColorType::Rgba
        } else {
            png::ColorType::Rgb
        });
        enc.set_depth(png::BitDepth::Eight);
        enc.set_source_srgb(png::SrgbRenderingIntent::RelativeColorimetric);
        enc.set_compression(png::Compression::Fast);
        let mut wr = enc.write_header().map_err(|e| e.to_string())?;
        if alpha {
            wr.write_image_data(self.pixels.as_flattened())
        } else {
            let data: Vec<_> = self
                .pixels
                .iter()
                .flat_map(|p| p[..3].iter().copied())
                .collect();
            wr.write_image_data(&data)
        }
        .map_err(|e| e.to_string())?;
        wr.finish().map_err(|e| e.to_string())
    }
    pub fn flatten(&mut self, background: [u8; 4]) {
        for pixel in &mut self.pixels {
            if pixel[3] != 255 {
                *pixel = over(background, *pixel, pixel[3] as f32 / 255.);
            }
        }
    }
    pub fn resolve_four_samples(self) -> Self {
        let w = self.w / 2;
        let h = self.h / 2;
        let mut out = Self::new(w, h, [0, 0, 0, 255]);
        for y in 0..h {
            for x in 0..w {
                let i = 2 * y * self.w + 2 * x;
                let samples = [i, i + 1, i + self.w, i + self.w + 1];
                let pixels = samples.map(|j| self.pixels[j]);
                let coverage: u16 = pixels.iter().map(|p| u16::from(p[3])).sum();
                let alpha = ((coverage + 2) / 4) as u8;
                // Filter premultiplied samples to keep hidden background RGB
                // out of silhouettes. PNG stores the unassociated color.
                out.pixels[y * w + x] = if alpha == 0 {
                    [0; 4]
                } else {
                    std::array::from_fn(|k| {
                        if k == 3 {
                            return alpha;
                        }
                        let [a, b, c, d] = pixels.map(|p| p[k]);
                        if a == b && a == c && a == d {
                            return a;
                        }
                        if coverage == 4 * 255 {
                            return srgb((linear(a) + linear(b) + linear(c) + linear(d)) * 0.25);
                        }
                        let sum = pixels
                            .iter()
                            .map(|p| linear(p[k]) * p[3] as f32)
                            .sum::<f32>();
                        srgb(sum / coverage as f32)
                    })
                };
            }
        }
        out
    }
    pub fn resized_pixel(&self, x: usize, y: usize, w: usize, h: usize) -> [u8; 4] {
        let px = ((x as f32 + 0.5) * self.w as f32 / w as f32 - 0.5).clamp(0., (self.w - 1) as f32);
        let py = ((y as f32 + 0.5) * self.h as f32 / h as f32 - 0.5).clamp(0., (self.h - 1) as f32);
        let x0 = px as usize;
        let y0 = py as usize;
        let fx = px - x0 as f32;
        let fy = py - y0 as f32;
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        std::array::from_fn(|c| {
            ((1. - fy)
                * ((1. - fx) * self.pixels[y0 * self.w + x0][c] as f32
                    + fx * self.pixels[y0 * self.w + x1][c] as f32)
                + fy * ((1. - fx) * self.pixels[y1 * self.w + x0][c] as f32
                    + fx * self.pixels[y1 * self.w + x1][c] as f32))
                .round() as u8
        })
    }
}
fn bounds(w: usize, h: usize) -> Result<(), String> {
    if w == 0 || h == 0 || w.checked_mul(h).is_none_or(|n| n > 32 * 1024 * 1024) {
        Err("image dimensions exceed inspection limit".into())
    } else {
        Ok(())
    }
}

pub(super) fn sheet(panels: &[(&Image, &str)], w: usize, h: usize) -> Image {
    let cols = panels.len().min(2);
    let band = 32;
    let mut out = Image::new(
        w * cols,
        (band + h) * panels.len().div_ceil(cols),
        [35, 39, 44, 255],
    );
    for (i, (im, label)) in panels.iter().enumerate() {
        let ox = i % cols * w;
        let oy = i / cols * (h + band);
        for y in 0..h {
            for x in 0..w {
                out.pixels[(oy + band + y) * out.w + ox + x] = im.resized_pixel(x, y, w, h)
            }
        }
        for (j, ch) in label.chars().take(w.saturating_sub(16) / 12).enumerate() {
            let rows = glyph(ch.to_ascii_uppercase());
            for (y, bits) in rows.iter().enumerate() {
                for x in 0..5 {
                    if bits & (1 << (4 - x)) != 0 {
                        for yy in 0..2 {
                            for xx in 0..2 {
                                out.pixels
                                    [(oy + 9 + 2 * y + yy) * out.w + ox + 8 + j * 12 + x * 2 + xx] =
                                    [235, 237, 241, 255]
                            }
                        }
                    }
                }
            }
        }
    }
    out
}
// Compact 5×7 glyphs keep contact sheets labeled on hosts without fonts.
fn glyph(ch: char) -> [u8; 7] {
    match ch {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 25, 21, 19, 19, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 0, 4],
        '/' => [1, 2, 2, 4, 8, 8, 16],
        ' ' => [0; 7],
        _ => [14, 17, 1, 2, 4, 0, 4],
    }
}
