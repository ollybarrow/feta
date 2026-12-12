use super::*;

impl App {
    pub(super) fn timeline(&mut self, ui: &mut Ui) {
        let n = self.state.frames.len();
        let mut i = self.position();
        ui.horizontal(|ui| {
            ui.label(cap("Timeline"));
            ui.add_space(8.);
            if ui
                .add_enabled(
                    n > 1,
                    Button::new(if self.play.is_some() {
                        "Pause replay"
                    } else {
                        "Play"
                    }),
                )
                .clicked()
            {
                if self.play.is_some() {
                    self.play = None;
                } else {
                    if i + 1 == n {
                        i = 0;
                        self.seek(i);
                    }
                    self.play = Some(Instant::now() + Duration::from_millis(1650));
                }
            }
            if ui.add_enabled(i > 0, Button::new("Previous")).clicked() {
                i -= 1;
                self.seek(i);
            }
            if ui.add_enabled(i + 1 < n, Button::new("Next")).clicked() {
                i += 1;
                self.seek(i);
            }
            if ui
                .selectable_label(self.active.is_none(), "Follow latest")
                .clicked()
            {
                self.seek(usize::MAX);
                i = self.position();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(f) = self.state.frames.get(i) {
                    ui.label(
                        RichText::new(format!("{:02} / {n:02}     {}", i + 1, f.label))
                            .color(INK)
                            .strong(),
                    );
                }
            });
        });
        let (bar, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 53.), Sense::click_and_drag());
        if n == 0 {
            ui.painter().text(
                bar.center(),
                Align2::CENTER_CENTER,
                "Waiting for the first checkpoint",
                FontId::proportional(14.),
                GRAY,
            );
            return;
        }
        let x = |j: usize| bar.left() + bar.width() * (j as f32 + 0.5) / n as f32;
        if let Some(p) = response.interact_pointer_pos() {
            let next = (((p.x - bar.left()) / bar.width()) * n as f32) as usize;
            i = next.min(n - 1);
            self.seek(i);
        }
        let at = |j: usize| pos2(x(j), bar.top() + 15.);
        let p = ui.painter();
        p.line_segment([at(0), at(n - 1)], Stroke::new(2., LINE));
        p.line_segment([at(0), at(i)], Stroke::new(2., TEAL));
        let skip = (n as f32 * 125. / bar.width()).ceil().max(1.) as usize;
        for (j, f) in self.state.frames.iter().enumerate() {
            let color = if !f.issues.is_empty() {
                RED
            } else if j <= i {
                TEAL
            } else {
                GRAY
            };
            if j == i {
                p.circle_stroke(at(j), 9., Stroke::new(1.5, color));
            }
            p.circle_filled(at(j), if j == i { 5.5 } else { 4. }, color);
            if j == i || (j % skip == 0 && j.abs_diff(i) >= skip) {
                let text = f.label.split(" · ").next().unwrap_or(&f.label);
                let text = if text.chars().count() > 19 {
                    format!("{}…", text.chars().take(17).collect::<String>())
                } else {
                    text.into()
                };
                p.text(
                    pos2(x(j), bar.bottom() - 10.),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(12.5),
                    color,
                );
            }
        }
        if !ui.ctx().wants_keyboard_input() {
            if i > 0 && ui.input(|s| s.key_pressed(Key::ArrowLeft)) {
                self.seek(i - 1);
            }
            if i + 1 < n && ui.input(|s| s.key_pressed(Key::ArrowRight)) {
                self.seek(i + 1);
            }
        }
    }
}
