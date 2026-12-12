mod encoder;
#[cfg(test)]
mod tests;

use eframe::egui::{ColorImage, Context, Event, UserData, ViewportCommand};
use encoder::{Encoder, FPS, FRAMES};
use feta::operations::{self, Fault};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

type Shot = Result<Value, String>;
pub(super) struct Capture {
    file: PathBuf,
    start: Instant,
    wait: u8,
    frame: Option<usize>,
    pending: Option<Arc<ColorImage>>,
    encoder: Option<Encoder>,
    pub result: Arc<Mutex<Option<Shot>>>,
}

impl Capture {
    pub fn new(path: &Path) -> Result<Self, Fault> {
        Self::prepare(path, "png", None)
    }

    pub fn movie(path: &Path) -> Result<Self, Fault> {
        Self::prepare(path, "mp4", Some(0))
    }

    fn prepare(path: &Path, ext: &str, frame: Option<usize>) -> Result<Self, Fault> {
        let kind = if frame.is_some() { "movie" } else { "snapshot" };
        if path.extension().is_none_or(|v| v != ext) {
            return Err(format!("{kind} expects a new .{ext} file").into());
        }
        operations::output_directory(path)?;
        if path.try_exists()? {
            return Err(format!("choose a new {kind} path").into());
        }
        Ok(Self {
            file: path.to_owned(),
            start: Instant::now(),
            wait: 3,
            frame,
            pending: None,
            encoder: None,
            result: Default::default(),
        })
    }

    // The UI draws the same pose until the matching GPU readback arrives.
    pub fn progress(&self) -> Option<f32> {
        self.frame
            .map(|n| n.min(FRAMES - 1) as f32 / (FRAMES - 1) as f32)
    }

    fn save(&self, image: &ColorImage) -> Shot {
        let [w, h] = image.size;
        let mut bytes = vec![];
        let mut encoder = png::Encoder::new(&mut bytes, w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .write_header()
            .and_then(|mut png| png.write_image_data(bytemuck::cast_slice(&image.pixels)))
            .map_err(|e| e.to_string())?;
        operations::write_new(&self.file, &bytes, |_| Ok(())).map_err(|e| e.message)?;
        Ok(json!({"snapshot":self.file,"width":w,"height":h}))
    }

    fn request(&self, ctx: &Context) {
        let tag = self.frame.map(UserData::new).unwrap_or_default();
        ctx.send_viewport_cmd(ViewportCommand::Screenshot(tag));
        ctx.request_repaint();
    }

    fn advance(&mut self, ctx: &Context, ready: bool) -> Result<Option<Value>, String> {
        if self.start.elapsed() > Duration::from_secs(90) {
            return Err(if self.frame.is_some() {
                "movie timed out"
            } else {
                "snapshot timed out"
            }
            .into());
        }
        if self.wait > 0 {
            if ready {
                self.wait -= 1;
                if self.wait == 0 {
                    self.request(ctx);
                }
                ctx.request_repaint();
            }
            return Ok(None);
        }

        if self.frame == Some(FRAMES) {
            let encoder = self.encoder.as_mut().unwrap();
            if encoder.finish(&self.file).map_err(|e| e.to_string())? {
                let [width, height] = encoder.output;
                return Ok(Some(
                    json!({"movie":self.file,"frames":FRAMES,"fps":FPS,"width":width,"height":height}),
                ));
            }
            ctx.request_repaint_after(Duration::from_millis(10));
            return Ok(None);
        }

        if self.pending.is_none() {
            self.pending = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    Event::Screenshot {
                        image, user_data, ..
                    } if self.frame
                        == user_data
                            .data
                            .as_ref()
                            .and_then(|v| v.downcast_ref::<usize>())
                            .copied() =>
                    {
                        Some(image.clone())
                    }
                    _ => None,
                })
            });
        }
        let Some(image) = &self.pending else {
            ctx.request_repaint();
            return Ok(None);
        };
        let Some(n) = self.frame else {
            return self.save(image).map(Some);
        };
        if self.encoder.is_none() {
            let dir = operations::output_directory(&self.file).map_err(|e| e.message)?;
            self.encoder = Some(Encoder::start(dir, image.size).map_err(|e| e.to_string())?);
        }
        let encoder = self.encoder.as_mut().unwrap();
        if image.size != encoder.input {
            return Err("viewport resized during movie export".into());
        }
        if encoder.push(&mut self.pending)? {
            self.start = Instant::now();
            self.frame = Some(n + 1);
            if n + 1 < FRAMES {
                self.request(ctx);
            }
        }
        ctx.request_repaint();
        Ok(None)
    }

    pub fn tick(&mut self, ctx: &Context, ready: bool, error: Option<&String>) {
        if self.result.lock().unwrap().is_none() {
            let next = match error {
                Some(err) => Err(err.clone()),
                None => self.advance(ctx, ready),
            };
            if let Some(outcome) = next.transpose() {
                self.encoder.take();
                *self.result.lock().unwrap() = Some(outcome);
            }
        }
        if self.result.lock().unwrap().is_some() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}
