mod sheet;
use super::sampling::{linear, srgb};
pub(super) use sheet::sheet;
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
        Self::decode_sized(data, None)
    }
    /// Enforce an aligned frame's dimensions from the header before decoding pixels.
    pub fn decode_sized(data: &[u8], expected: Option<[usize; 2]>) -> Result<Self, String> {
        if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            let mut decoder = png::Decoder::new(Cursor::new(data));
            decoder
                .set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
            let header = decoder.read_header_info().map_err(|e| e.to_string())?;
            let (w, h) = (header.width as usize, header.height as usize);
            bounds(w, h, expected)?;
            let mut r = decoder.read_info().map_err(|e| e.to_string())?;
            let mut out = vec![0; r.output_buffer_size()];
            let info = r.next_frame(&mut out).map_err(|e| e.to_string())?;
            return Self::channels(w, h, &out[..info.buffer_size()], info.color_type.samples());
        }
        if data.starts_with(&[0xff, 0xd8]) {
            let mut d = jpeg_decoder::Decoder::new(Cursor::new(data));
            d.read_info().map_err(|e| e.to_string())?;
            let i = d.info().ok_or("missing JPEG metadata")?;
            let (w, h) = (i.width as usize, i.height as usize);
            bounds(w, h, expected)?;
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
fn bounds(w: usize, h: usize, expected: Option<[usize; 2]>) -> Result<(), String> {
    if let Some([width, height]) = expected {
        if w != width || h != height {
            return Err(format!(
                "image must match the {width} × {height} pixel frame"
            ));
        }
    }
    if w == 0 || h == 0 || w.checked_mul(h).is_none_or(|n| n > 32 * 1024 * 1024) {
        Err("image dimensions exceed inspection limit".into())
    } else {
        Ok(())
    }
}
