//! Measure with the same embedded typeface and kerning used for output.
use super::{
    over,
    plan::{Cue, Slot},
    Image,
};
use ab_glyph::{point, Font, FontRef, Glyph, ScaleFont};

struct Line {
    glyphs: Vec<Glyph>,
    width: usize,
    height: usize,
}

impl Line {
    fn new(font: &FontRef, text: &str, height: usize) -> Result<Self, String> {
        if text.trim().is_empty() || text.chars().count() > 64 || text.chars().any(char::is_control)
        {
            return Err("use a single nonblank line of up to 64 characters".into());
        }
        let scaled = font.as_scaled(height as f32);
        let mut glyphs = Vec::new();
        let (mut pen, mut previous) = (0., None);
        for ch in text.chars() {
            let mut glyph = scaled.scaled_glyph(ch);
            if glyph.id.0 == 0 {
                return Err(format!("unsupported character {ch:?} in callout"));
            }
            if let Some(prev) = previous {
                pen += scaled.kern(prev, glyph.id);
            }
            glyph.position = point(pen, scaled.ascent());
            pen += scaled.h_advance(glyph.id);
            previous = Some(glyph.id);
            glyphs.push(glyph);
        }
        Ok(Self {
            glyphs,
            width: pen.ceil() as usize,
            height,
        })
    }

    fn paint(&self, font: &FontRef, image: &mut Image, [x, y]: [usize; 2], title: bool) {
        let ink = if title {
            [16, 24, 32, 255]
        } else {
            [64, 76, 89, 255]
        };
        for glyph in &self.glyphs {
            let Some(outline) = font.outline_glyph(glyph.clone()) else {
                continue;
            };
            let pos = outline.px_bounds().min;
            outline.draw(|dx, dy, a| {
                let x = x as i32 + pos.x as i32 + dx as i32;
                let y = y as i32 + pos.y as i32 + dy as i32;
                if (0..image.w as i32).contains(&x) && (0..image.h as i32).contains(&y) {
                    let p = &mut image.pixels[y as usize * image.w + x as usize];
                    *p = over(*p, ink, a.clamp(0., 1.).sqrt());
                }
            });
        }
    }
}

pub(super) struct Card {
    pub rect: [usize; 4],
    title: Line,
    detail: Option<Line>,
    pad: usize,
}

impl Card {
    pub fn layout(font: &FontRef, cue: &Cue, [w, h]: [usize; 2]) -> Result<Self, String> {
        let unit = w.min(h) as f32 / 720.;
        let title = Line::new(font, &cue.text, ((36. * unit).round() as usize).max(17))?;
        let detail = cue
            .detail
            .as_ref()
            .map(|line| Line::new(font, line, ((26. * unit).round() as usize).max(13)))
            .transpose()?;
        let pad = (title.height * 4 / 9).max(8);
        let width = title.width.max(detail.as_ref().map_or(0, |d| d.width)) + pad * 3;
        let height = title.height + detail.as_ref().map_or(0, |d| d.height + pad / 4) + pad * 2;
        let margin = (w.min(h) / 21).max(10);
        if width + margin * 2 > w / 2 {
            return Err(format!(
                "text is too wide for a {w} px frame. Shorten the line or widen the frame"
            ));
        }
        use Slot::*;
        let x = match cue.slot {
            TopLeft | MiddleLeft | BottomLeft => margin,
            _ => w - margin - width,
        };
        let y = match cue.slot {
            TopLeft | TopRight => margin,
            MiddleLeft | MiddleRight => (h - height) / 2,
            BottomLeft | BottomRight => h - margin - height,
        };
        Ok(Self {
            rect: [x, y, width, height],
            title,
            detail,
            pad,
        })
    }

    pub fn lettering(&self, font: &FontRef, image: &mut Image) {
        let x = self.pad * 2;
        let y = self.pad;
        self.title.paint(font, image, [x, y], true);
        if let Some(detail) = &self.detail {
            detail.paint(
                font,
                image,
                [x, y + self.title.height + self.pad / 4],
                false,
            );
        }
    }
}
