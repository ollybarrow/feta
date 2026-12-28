use super::{Canvas, Color, Point, PRINT_HEIGHT, WIDTH};
use ab_glyph::{point, Font, FontRef, Glyph, ScaleFont};
use std::sync::LazyLock;

static FONT: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT).expect("bundled Ubuntu font")
});

pub(super) struct Label {
    pub text: String,
    pub pos: Point,
    pub size: usize,
    pub width: f32,
    pub ascent: f32,
    color: Color,
    bold: bool,
}

/// Measure, paint and place searchable text with the same glyph advances.
fn layout(text: &str, size: usize, bold: bool, mut visit: impl FnMut(Glyph)) -> f32 {
    let scaled = FONT.as_scaled(size as f32);
    let spacing = if bold { size as f32 / 24. } else { 0. };
    let (mut x, mut prev) = (0., None);
    for ch in text.chars() {
        let mut glyph = scaled.scaled_glyph(ch);
        if let Some(id) = prev {
            x += scaled.kern(id, glyph.id);
        }
        glyph.position = point(x, scaled.ascent());
        x += scaled.h_advance(glyph.id) + spacing;
        prev = Some(glyph.id);
        visit(glyph);
    }
    x
}

pub(super) fn width(text: &str, size: usize, bold: bool) -> f32 {
    layout(text, size, bold, |_| {})
}

impl Label {
    pub fn new(
        pos: Point,
        text: &str,
        size: usize,
        color: Color,
        bold: bool,
    ) -> Result<Self, String> {
        if let Some(ch) = text
            .chars()
            .find(|c| c.is_control() || FONT.glyph_id(*c).0 == 0)
        {
            return Err(format!("unsupported character {ch:?} in guide text"));
        }
        let width = width(text, size, bold);
        if size == 0
            || pos[0].saturating_add(width.ceil() as usize) > WIDTH
            || pos[1].saturating_add(size) > PRINT_HEIGHT
        {
            return Err(format!("text does not fit the guide page: {text}"));
        }
        Ok(Self {
            text: text.into(),
            pos,
            width,
            size,
            ascent: FONT.as_scaled(size as f32).ascent(),
            bold,
            color,
        })
    }

    pub fn draw(&self, canvas: &mut Canvas) {
        let [left, top] = self.pos.map(|x| (x * canvas.scale) as i32);
        let size = self.size * canvas.scale;
        // The bundled face has no bold companion. Expand the coverage mask
        // in both axes while preserving the measured glyph advances.
        let extra = if self.bold {
            (size as f32 / 24.).round() as usize
        } else {
            0
        };
        layout(&self.text, size, self.bold, |glyph| {
            let Some(shape) = FONT.outline_glyph(glyph) else {
                return;
            };
            let bounds = shape.px_bounds();
            let x = left + bounds.min.x as i32;
            let y = top + bounds.min.y as i32 - (extra / 2) as i32;
            let w = bounds.width() as usize + extra;
            let h = bounds.height() as usize + extra;
            let mut mask = vec![0f32; w * h];
            shape.draw(|dx, dy, alpha| {
                if alpha > 0. {
                    let index = dy as usize * w + dx as usize;
                    for j in 0..=extra {
                        for i in 0..=extra {
                            let a = &mut mask[index + j * w + i];
                            *a = a.max(alpha);
                        }
                    }
                }
            });
            for (i, a) in mask.into_iter().enumerate() {
                if a > 0. {
                    canvas.blend(
                        (x + (i % w) as i32) as usize,
                        (y + (i / w) as i32) as usize,
                        self.color,
                        a.sqrt(),
                    );
                }
            }
        });
    }
}
