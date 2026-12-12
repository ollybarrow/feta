mod canvas;
mod capture;
mod groups;
mod header;
mod inspector;
mod pane;
mod style;
mod swarm;
mod timeline;
mod window;

use super::{
    frames::{Frame, Paint, COLORS},
    project::{self, Project},
    View,
};
use crate::studio::control;
use eframe::{
    egui::{self, *},
    egui_wgpu::RenderState,
};
use feta::inspect::Orbit;
use pane::Pane;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use style::*;
pub(super) use window::window;

struct App {
    root: PathBuf,
    state: Project,
    gpu: RenderState,
    subject: Pane,
    previous: Pane,
    candidate: Option<String>,
    active: Option<String>,
    compare: bool,
    paint: Paint,
    input: String,
    notice: String,
    confirm_stop: bool,
    orbit: Orbit,
    next_scan: Instant,
    play: Option<Instant>,
    swarm: Option<swarm::Player>,
    capture: Option<capture::Capture>,
    running: window::Running,
    error: Option<String>,
}

impl App {
    fn position(&self) -> usize {
        let frames = &self.state.frames;
        self.active
            .as_ref()
            .and_then(|id| frames.iter().position(|f| &f.id == id))
            .unwrap_or_else(|| frames.len().saturating_sub(1))
    }
    fn seek(&mut self, n: usize) {
        self.active = self.state.frames.get(n).map(|f| f.id.clone());
        self.play = None;
    }
    fn refresh(&mut self, ctx: &Context) {
        let now = Instant::now();
        if self.capture.is_none() && now >= self.next_scan {
            self.next_scan = now + Duration::from_millis(450);
            match project::read(&self.root, self.candidate.as_deref()) {
                Ok(data) => {
                    self.state = data;
                    self.error = None;
                }
                Err(message) => self.error = Some(message),
            }
        }
        if self.play.is_some_and(|t| now >= t)
            && (self.subject.loaded() || self.subject.error.is_some())
        {
            let next = self.position() + 1;
            self.seek(next);
            if self.active.is_some() {
                self.play = Some(now + Duration::from_millis(1650));
            }
        }
        let i = self.position();
        let frames = &self.state.frames;
        let animating = self.swarm.is_some();
        let compare = !animating && self.compare && i > 0;
        let paint = if animating {
            &Paint::Original
        } else {
            &self.paint
        };
        let a = self
            .subject
            .update(&self.gpu, ctx, frames.get(i), paint, animating);
        let b = self.previous.update(
            &self.gpu,
            ctx,
            if compare { frames.get(i - 1) } else { None },
            &self.paint,
            false,
        );
        if a {
            if let Some(player) = &mut self.swarm {
                player.restart();
            }
        }
        if a || b {
            self.subject.invalidate();
            self.previous.invalidate();
        }
        ctx.request_repaint_after(Duration::from_millis(350));
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if self.running.failed() && !self.root.is_dir() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if ctx.cumulative_frame_nr() == 0 {
            setup(ctx);
        }
        self.refresh(ctx);
        if let Some(capture) = &mut self.capture {
            let ready = self.subject.loaded()
                && (self.swarm.is_some() || !self.compare || self.previous.loaded());
            let error = self.subject.error.as_ref().or(self.previous.error.as_ref());
            capture.tick(ctx, ready, error);
        }
        if self.swarm.is_some() {
            CentralPanel::default()
                .frame(strip(CANVAS, 0, 0))
                .show(ctx, |ui| self.replay(ui));
            return;
        }
        TopBottomPanel::top("mast")
            .exact_height(58.)
            .frame(strip(INK, 18, 0))
            .show(ctx, |ui| self.header(ui));
        TopBottomPanel::bottom("history")
            .exact_height(116.)
            .frame(strip(PAPER, 18, 10))
            .show(ctx, |ui| self.timeline(ui));
        SidePanel::right("checks")
            .resizable(true)
            .default_width(308.)
            .width_range(258.0..=450.0)
            .frame(strip(Color32::WHITE, 16, 14))
            .show(ctx, |ui| self.inspector(ui));
        CentralPanel::default()
            .frame(strip(CANVAS, 0, 0))
            .show(ctx, |ui| self.viewport(ui));
    }
}
