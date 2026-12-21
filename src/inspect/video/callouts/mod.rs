//! Named-part film annotations. Every frame can be rendered independently,
//! including a random-access proof or an out-of-order MP4 worker.
mod draw;
mod plan;
#[cfg(test)]
mod tests;
mod tracking;
mod typeface;
use super::{over, Image, Video};
use ab_glyph::FontRef;
use serde_json::Value;
pub(super) use tracking::Tracker;

pub(super) struct Plan {
    labels: Vec<plan::Label>,
    accent: [u8; 3],
    font: FontRef<'static>,
}

pub(super) struct Overlay {
    pub image: Image,
    pub report: Value,
}

impl Overlay {
    pub fn composite(&self, base: &mut Image) {
        for (pixel, &front) in base.pixels.iter_mut().zip(&self.image.pixels) {
            if front[3] != 0 {
                *pixel = over(*pixel, front, f32::from(front[3]) / 255.);
            }
        }
    }
}

impl Video {
    pub(super) fn tracker(&self, index: usize) -> Option<Tracker<'_>> {
        self.callouts
            .as_ref()
            .map(|plan| Tracker::new(plan, index, self.size, self.world.meshes.len()))
    }

    pub(super) fn composite(&self, index: usize) -> Result<(Image, Option<Value>), String> {
        self.with_frame(index, |frame| {
            let mut image = frame.render(self.size)?;
            let Some(mut tracker) = self.tracker(index) else {
                return Ok((image, None));
            };
            if !tracker.active() {
                return Ok((image, Some(Value::Array(Vec::new()))));
            }
            frame.visible(self.size, |i, part, _, _| tracker.mark(i, part));
            let overlay = tracker.finish();
            overlay.composite(&mut image);
            Ok((image, Some(overlay.report)))
        })
    }

    /// Opaque composite PNG with the active callouts and their visible targets.
    pub fn png_proof(&self, index: usize) -> Result<(Vec<u8>, Option<Value>), String> {
        let (image, info) = self.composite(index)?;
        let mut bytes = Vec::new();
        image.encode_png(&mut bytes, false)?;
        Ok((bytes, info))
    }
}
