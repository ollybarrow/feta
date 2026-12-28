//! Keep drawing commands, not print-size bitmaps, between pages. Coordinates
//! refer to the 1200px screen edition. Print at double the linear resolution.
mod canvas;
mod document;
mod lettering;
#[cfg(test)]
mod tests;

use canvas::Canvas;
use lettering::Label;

const WIDTH: usize = 1200;
const HEIGHT: usize = 1580;
const PRINT_HEIGHT: usize = HEIGHT + 60;
type Color = [u8; 3];
type Point = [usize; 2];
type Rect = [usize; 4];

enum Mark {
    Rect(Rect, usize, Color, Option<(Color, usize)>),
    Line(Point, Point, Color, usize),
    Picture(Rect, Vec<u8>),
    Text(Label),
}

pub(super) struct Page {
    marks: Vec<Mark>,
}

impl Page {
    pub fn new() -> Self {
        Self { marks: Vec::new() }
    }

    pub fn rect(&mut self, rect: Rect, radius: usize, fill: Color, border: Option<(Color, usize)>) {
        self.marks.push(Mark::Rect(rect, radius, fill, border));
    }

    pub fn line(&mut self, from: Point, to: Point, color: Color, thickness: usize) {
        self.marks.push(Mark::Line(from, to, color, thickness));
    }

    /// Supply contiguous RGB at the logical size or double both dimensions
    /// for print-quality pictures. Screen exports average each 2×2 block.
    pub fn paste(&mut self, rect: Rect, rgb: &[u8]) {
        self.marks.push(Mark::Picture(rect, rgb.to_vec()));
    }

    pub fn text(
        &mut self,
        pos: Point,
        text: &str,
        size: usize,
        color: Color,
        bold: bool,
    ) -> Result<(), String> {
        let label = Label::new(pos, text, size, color, bold)?;
        if pos[1] + size > HEIGHT {
            return Err(format!("text exceeds the page height: {text}"));
        }
        self.marks.push(Mark::Text(label));
        Ok(())
    }

    fn paint(&self, canvas: &mut Canvas) -> Result<(), String> {
        for mark in &self.marks {
            match mark {
                Mark::Rect(rect, radius, fill, border) => {
                    canvas.rect(*rect, *radius, *fill, *border)
                }
                Mark::Line(from, to, color, thickness) => {
                    canvas.line(*from, *to, *color, *thickness)
                }
                Mark::Picture(rect, rgb) => canvas.paste(*rect, rgb)?,
                Mark::Text(label) => label.draw(canvas),
            }
        }
        Ok(())
    }

    pub fn crop_png(&self, height: usize) -> Result<Vec<u8>, String> {
        if !(1..=HEIGHT).contains(&height) {
            return Err("invalid guide crop".into());
        }
        let mut canvas = Canvas::new(HEIGHT, 1);
        self.paint(&mut canvas)?;
        let mut bytes = Vec::new();
        let mut png = png::Encoder::new(&mut bytes, WIDTH as u32, height as u32);
        png.set_color(png::ColorType::Rgb);
        png.set_depth(png::BitDepth::Eight);
        png.write_header()
            .and_then(|mut writer| writer.write_image_data(&canvas.rgb[..3 * WIDTH * height]))
            .map_err(|e| e.to_string())?;
        Ok(bytes)
    }
}

pub(super) fn measure(text: &str, size: usize, bold: bool) -> usize {
    lettering::width(text, size, bold).ceil() as usize
}

pub(super) fn pdf(pages: &[Page], title: &str) -> Result<Vec<u8>, String> {
    document::write(pages, title)
}
