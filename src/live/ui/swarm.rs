//! A staged, seekable build of one real checkpoint. No worker activity is
//! simulated in Studio status, and playback never edits the source project.
mod controls;
mod guides;
mod motion;
mod title;

use super::*;
use feta::inspect::LiveProjection;
pub(super) use motion::Plan;

pub(super) struct Scene {
    pub image: TextureId,
    pub sample: motion::Sample,
    pub projection: LiveProjection,
    pub owners: Vec<usize>,
}

pub(super) struct Player {
    progress: f32,
    playing: bool,
    speed: f32,
    last: Option<Instant>,
    guides: bool,
    camera: Orbit,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            progress: 0.,
            playing: true,
            speed: 1.,
            last: None,
            guides: true,
            camera: Orbit::default(),
        }
    }
}

impl Player {
    pub fn restart(&mut self) {
        self.last = None;
        self.progress = 0.;
        self.playing = true;
    }

    fn toggle(&mut self) {
        if self.progress >= 1. {
            self.restart();
        } else {
            self.playing = !self.playing;
            self.last = None;
        }
    }

    fn tick(&mut self, ctx: &Context, capture: Option<&capture::Capture>) {
        if let Some(c) = capture {
            self.progress = c.progress().unwrap_or(0.42);
        } else if self.playing {
            let now = Instant::now();
            if let Some(last) = self.last.replace(now) {
                self.progress = (self.progress
                    + now.duration_since(last).as_secs_f32() * self.speed / 10.)
                    .min(1.);
            }
            self.playing = self.progress < 1.;
            ctx.request_repaint();
        }
    }

    fn orbit(&self) -> Orbit {
        let sweep = motion::ease(self.progress);
        Orbit {
            yaw: self.camera.yaw + 0.41 * (1. - sweep),
            pitch: self.camera.pitch + 0.08 * (1. - sweep),
            zoom: self.camera.zoom * (0.815 + 0.045 * motion::ease((self.progress - 0.74) / 0.24)),
            pan: [self.camera.pan[0], self.camera.pan[1] - 0.009],
        }
    }
}

impl App {
    pub(super) fn replay(&mut self, ui: &mut Ui) {
        let mut player = self.swarm.take().unwrap();
        let rect = ui.max_rect();
        let interactive = self.capture.is_none();
        if interactive {
            let hit = ui.interact(
                rect.shrink2(vec2(0., 82.)),
                ui.id().with("orbit"),
                Sense::click_and_drag(),
            );
            canvas::camera(ui, hit, rect.width(), &mut player.camera);
            if ui.input(|s| s.key_pressed(Key::Space)) {
                player.toggle();
            }
        }
        if self.subject.loaded() {
            player.tick(ui.ctx(), self.capture.as_ref());
        }
        let pixels = rect.size()
            * ui.ctx()
                .pixels_per_point()
                .min(2400. / rect.width().max(rect.height()));
        let size = [pixels.x.max(1.) as u32, pixels.y.max(1.) as u32];
        let output = self
            .subject
            .swarm(&self.gpu, size, player.orbit(), player.progress);
        let mut exit = false;
        match output {
            Ok(Some(scene)) => {
                let frame = self.subject.inspected().unwrap();
                let p = ui.painter();
                p.image(
                    scene.image,
                    rect,
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
                if player.guides {
                    title::grid(p, rect, player.progress);
                }
                guides::overlay(p, rect, &scene, frame, player.guides, player.progress);
                let total = scene.sample.poses.len();
                title::heading(ui, &frame.name, &frame.label, rect);
                controls::dock(ui, rect, &mut player, &scene, total, interactive);
            }
            other => {
                if let Err(e) = other {
                    self.subject.error = Some(e);
                }
                let msg = self
                    .subject
                    .error
                    .as_ref()
                    .or(self.error.as_ref())
                    .map(String::as_str)
                    .unwrap_or_else(|| {
                        if self.running.failed() {
                            "Studio stopped"
                        } else if self.state.frames.is_empty() {
                            "Waiting for the first assembly"
                        } else {
                            "Preparing assembly…"
                        }
                    });
                let text = ui.painter().layout(
                    msg.into(),
                    FontId::proportional(19.),
                    INK,
                    rect.width() * 0.75,
                );
                ui.painter()
                    .galley(rect.center() - text.size() * 0.5, text, INK);
            }
        }
        if interactive {
            exit = title::back(ui, rect) || ui.input(|s| s.key_pressed(Key::Escape));
        }
        if exit {
            ui.ctx().request_repaint();
        } else {
            self.swarm = Some(player);
        }
    }
}
