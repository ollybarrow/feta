use super::{Color, Point, Rect, WIDTH};

pub(super) struct Canvas {
    pub rgb: Vec<u8>,
    pub scale: usize,
    width: usize,
    height: usize,
}

impl Canvas {
    pub fn new(height: usize, scale: usize) -> Self {
        Self {
            rgb: vec![255; 3 * WIDTH * height * scale * scale],
            scale,
            width: WIDTH * scale,
            height: height * scale,
        }
    }

    pub fn blend(&mut self, x: usize, y: usize, color: Color, coverage: f32) {
        if x >= self.width || y >= self.height || coverage <= 0. {
            return;
        }
        let i = 3 * (y * self.width + x);
        let pixel = &mut self.rgb[i..i + 3];
        if coverage >= 1. {
            pixel.copy_from_slice(&color);
        } else {
            for (c, new) in pixel.iter_mut().zip(color) {
                *c = (f32::from(*c) * (1. - coverage) + f32::from(new) * coverage).round() as u8;
            }
        }
    }

    pub fn paste(&mut self, [x, y, w, h]: Rect, rgb: &[u8]) -> Result<(), String> {
        if x.saturating_add(w) > WIDTH
            || y.saturating_add(h) > self.height / self.scale
            || w == 0
            || h == 0
            || (rgb.len() != w * h * 3 && rgb.len() != w * h * 12)
        {
            return Err("invalid guide picture dimensions".into());
        }
        let source_scale = if rgb.len() == w * h * 3 { 1 } else { 2 };
        let origin = (y * self.width + x) * self.scale * 3;
        let stride = self.width * 3;
        if source_scale == self.scale {
            // Keep every print-resolution sample when drawing the PDF.
            for (dy, row) in rgb.chunks_exact(w * 3 * self.scale).enumerate() {
                let i = origin + dy * stride;
                self.rgb[i..i + row.len()].copy_from_slice(row);
            }
        } else if self.scale == 1 {
            // Average each block of four RGB samples for the screen version.
            for (dy, pair) in rgb.chunks_exact(w * 12).enumerate() {
                let (top, bottom) = pair.split_at(w * 6);
                let row = origin + dy * stride;
                for x in 0..w {
                    for c in 0..3 {
                        let j = x * 6 + c;
                        let sum = u16::from(top[j])
                            + u16::from(top[j + 3])
                            + u16::from(bottom[j])
                            + u16::from(bottom[j + 3]);
                        self.rgb[row + x * 3 + c] = ((sum + 2) / 4) as u8;
                    }
                }
            }
        } else {
            // A screen-only picture contributes one sample per four print pixels.
            for (dy, row) in rgb.chunks_exact(w * 3).enumerate() {
                let i = origin + dy * 2 * stride;
                for (src, dst) in row
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .zip(self.rgb[i..].as_chunks_mut::<6>().0)
                {
                    dst[..3].copy_from_slice(src);
                    dst[3..].copy_from_slice(src);
                }
                self.rgb.copy_within(i..i + row.len() * 2, i + stride);
            }
        }
        Ok(())
    }

    pub fn rect(&mut self, rect: Rect, radius: usize, fill: Color, border: Option<(Color, usize)>) {
        let [left, top, width, height] = rect.map(|v| v * self.scale);
        let r = (radius * self.scale).min(width / 2).min(height / 2) as f32;
        let (edge, stroke) = border.unwrap_or((fill, 0));
        let line = (stroke * self.scale) as f32;
        for y in 0..height {
            let dy = y.min(height - 1 - y) as f32 + 0.5;
            for x in 0..width {
                let dx = x.min(width - 1 - x) as f32 + 0.5;
                let inside = if dx < r && dy < r {
                    r - (r - dx).hypot(r - dy)
                } else {
                    dx.min(dy)
                };
                if line > 0. && inside < line + 0.5 {
                    self.blend(left + x, top + y, edge, inside + 0.5);
                    self.blend(left + x, top + y, fill, inside + 0.5 - line);
                } else {
                    self.blend(left + x, top + y, fill, inside + 0.5);
                }
            }
        }
    }

    pub fn line(&mut self, from: Point, to: Point, color: Color, thickness: usize) {
        let s = self.scale as f32;
        let [ax, ay] = from.map(|v| (v as f32 + 0.5) * s);
        let [bx, by] = to.map(|v| (v as f32 + 0.5) * s);
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = (dx * dx + dy * dy).max(1.);
        let r = thickness as f32 * s * 0.5;
        let rows = (ay.min(by) - r) as usize..=(ay.max(by) + r) as usize;
        let cols = (ax.min(bx) - r) as usize..=(ax.max(bx) + r) as usize;
        for y in rows {
            let v = y as f32 + 0.5 - ay;
            for x in cols.clone() {
                let u = x as f32 + 0.5 - ax;
                let t = ((u * dx + v * dy) / len2).clamp(0., 1.);
                let d = (u - t * dx).hypot(v - t * dy);
                self.blend(x, y, color, r + 0.5 - d);
            }
        }
    }
}
