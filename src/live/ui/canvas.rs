use super::*;

impl App {
    pub(super) fn viewport(&mut self, ui: &mut Ui) {
        strip(PAPER, 12, 10).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.paint, Paint::Original, "Shaded");
                ui.selectable_value(&mut self.paint, Paint::Owners, "Agents");
                ui.selectable_value(&mut self.paint, Paint::Defects, "Issues + repairs");
                ui.separator();
                if ui
                    .button("Swarm")
                    .on_hover_text("Replay this assembly with animated cursors")
                    .clicked()
                {
                    self.play = None;
                    self.swarm = Some(swarm::Player::default());
                    ui.ctx().request_repaint();
                }
                let available = self.position() > 0;
                ui.add_enabled_ui(available, |ui| {
                    ui.toggle_value(&mut self.compare, "Compare")
                        .on_hover_text("Previous and selected checkpoints with one camera");
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Fit").clicked() {
                        self.orbit = Orbit::default();
                    }
                    if ui.button("Front").clicked() {
                        self.orbit = Orbit {
                            yaw: 0.,
                            pitch: 0.,
                            ..Default::default()
                        };
                    }
                    if ui.button("Side").clicked() {
                        self.orbit = Orbit {
                            yaw: std::f32::consts::FRAC_PI_2,
                            pitch: 0.,
                            ..Default::default()
                        };
                    }
                });
            });
        });
        let size = ui.available_size();
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let compare = self.compare && self.position() > 0;
        let width = if compare {
            rect.width() * 0.5 - 1.
        } else {
            rect.width()
        };
        camera(ui, response, width, &mut self.orbit);
        if self.state.frames.is_empty() {
            let message = if self.running.failed() {
                "Studio stopped"
            } else {
                "Waiting for geometry"
            };
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                message,
                FontId::proportional(23.),
                INK,
            );
            ui.painter().text(
                rect.center() + vec2(0., 33.),
                Align2::CENTER_CENTER,
                "Completed assemblies will appear here.",
                FontId::proportional(14.),
                GRAY,
            );
            return;
        }
        let right = Rect::from_min_max(pos2(rect.right() - width, rect.top()), rect.max);
        if compare {
            let left = Rect::from_min_max(rect.min, pos2(rect.left() + width, rect.bottom()));
            draw(
                ui,
                &self.gpu,
                left,
                &mut self.previous,
                &self.subject,
                self.orbit,
                "Before",
            );
        }
        draw(
            ui,
            &self.gpu,
            right,
            &mut self.subject,
            &self.previous,
            self.orbit,
            if compare { "After" } else { "" },
        );
        let hint = match &self.paint {
            Paint::Defects => "Red · failed or named part       Amber · changed in next repair",
            Paint::Select(_) => "Highlighted measurement    /    Shaded to clear",
            _ => "Drag to orbit     ·     Scroll to zoom     ·     Right-drag to pan",
        };
        ui.painter().text(
            rect.center_bottom() - vec2(0., 14.),
            Align2::CENTER_CENTER,
            hint,
            FontId::proportional(12.),
            GRAY,
        );
    }
}

fn draw(
    ui: &Ui,
    gpu: &RenderState,
    area: Rect,
    pane: &mut Pane,
    other: &Pane,
    orbit: Orbit,
    tag: &str,
) {
    let scale = ui
        .ctx()
        .pixels_per_point()
        .min(2400. / area.width().max(area.height()));
    let size = area.size() * scale;
    let pixels = [size.x.max(1.) as u32, size.y.max(1.) as u32];
    let p = ui.painter().with_clip_rect(area);
    match pane.image(gpu, pixels, orbit, other) {
        Ok(Some(id)) => {
            p.image(
                id,
                area,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
            if let Some(f) = pane.inspected() {
                let text = if tag.is_empty() {
                    f.label.clone()
                } else {
                    format!("{tag}    /    {}", f.label)
                };
                p.text(
                    area.min + vec2(15., 12.),
                    Align2::LEFT_TOP,
                    text,
                    FontId::proportional(14.),
                    INK,
                );
            }
        }
        value => {
            let msg = value
                .err()
                .or_else(|| pane.error.clone())
                .unwrap_or_else(|| "Loading geometry…".into());
            let text = p.layout(
                msg,
                FontId::proportional(14.),
                GRAY,
                (area.width() - 60.).max(90.),
            );
            p.galley(area.center() - text.size() * 0.5, text, GRAY);
        }
    }
}

pub(super) fn camera(ui: &Ui, response: Response, width: f32, orbit: &mut Orbit) {
    let delta = response.drag_delta();
    if response.dragged_by(PointerButton::Secondary) || response.dragged_by(PointerButton::Middle) {
        orbit.pan[0] += delta.x / width;
        orbit.pan[1] += delta.y / width;
    } else if response.dragged() {
        orbit.yaw -= delta.x * 0.007;
        orbit.pitch = (orbit.pitch + delta.y * 0.007).clamp(-1.54, 1.54);
    }
    if response.double_clicked() {
        *orbit = Orbit::default();
    }
    if response.hovered() {
        let s = ui.input(|i| i.zoom_delta() * (i.smooth_scroll_delta.y * 0.004).exp());
        orbit.zoom = (orbit.zoom * s).clamp(0.25, 16.);
    }
    response.on_hover_cursor(CursorIcon::Grab);
}
