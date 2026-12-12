use super::*;

impl App {
    fn send(&mut self, action: &str) {
        let change = (action == "redirect").then_some(self.input.as_str());
        match control::submit(&self.root, action, change) {
            Ok(state) => {
                self.state.control = state;
                self.notice.clear();
                self.confirm_stop = false;
                if change.is_some() {
                    self.input.clear();
                    self.seek(usize::MAX);
                }
                self.next_scan = Instant::now();
            }
            Err(e) => self.notice = e.message,
        }
    }
    fn controls(&mut self, ui: &mut Ui) {
        let paused = self.state.control["paused"] == true;
        ui.horizontal(|ui| {
            ui.label(cap("Direction"));
            if ui
                .small_button(if paused { "Resume" } else { "Pause" })
                .clicked()
            {
                self.send(if paused { "resume" } else { "pause" });
            }
            if ui.small_button("Stop").clicked() {
                self.confirm_stop = true;
            }
        });
        if self.confirm_stop {
            ui.label("Cancel the run? Checkpoints will stay on disk.");
            ui.horizontal(|ui| {
                if ui.button("Keep running").clicked() {
                    self.confirm_stop = false;
                }
                if ui.button(RichText::new("Cancel run").color(RED)).clicked() {
                    self.send("cancel");
                }
            });
        }
        ui.add(
            TextEdit::multiline(&mut self.input)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("Keep the frame. Change the finish to brushed copper…"),
        );
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!self.input.trim().is_empty(), |ui| {
                if primary(ui, "Redirect") {
                    self.send("redirect");
                }
            });
            if self.state.control["measurements_frozen"] == true {
                ui.small("Dimensions locked");
            }
        });
        if paused {
            ui.colored_label(TEAL, "Pauses at checkpoints. Budget clock still runs.");
        }
        if !self.notice.is_empty() {
            ui.colored_label(RED, &self.notice);
        }
        ui.separator();
    }
    pub(super) fn inspector(&mut self, ui: &mut Ui) {
        let name = self
            .subject
            .inspected()
            .map(|f| f.name.as_str())
            .filter(|n| !n.is_empty())
            .unwrap_or(&self.state.name);
        ui.add(Label::new(RichText::new(name).size(19.).strong()).wrap())
            .on_hover_text(name);
        if let Some((parts, tris)) = self.subject.counts() {
            ui.label(
                RichText::new(format!("{parts} parts    /    {} triangles", grouped(tris)))
                    .color(GRAY)
                    .size(13.),
            );
        }
        if let Some(e) = &self.error {
            ui.colored_label(RED, e);
        }
        ui.separator();
        if self.state.control["closed"] == false && self.state.control["cancelled"] != true {
            self.controls(ui);
        }
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.competition(ui);
                if let Some(msg) = self.state.status["error"].as_str() {
                    ui.colored_label(RED, msg);
                }
                if let Some(note) = self.state.control["instructions"]
                    .as_array()
                    .and_then(|a| a.last())
                    .and_then(|v| v.as_str())
                {
                    let pending = self.state.control["pending"].as_u64().unwrap_or_default() > 0;
                    ui.label(cap(if pending {
                        "Queued change"
                    } else {
                        "Last direction"
                    }));
                    ui.label(note);
                    ui.separator();
                }
                if !self.state.jobs.is_empty() {
                    ui.label(cap("Modelers"));
                    for (i, (id, stage)) in self.state.jobs.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let [r, g, b] = COLORS[i % COLORS.len()];
                            dot(ui, Color32::from_rgb(r, g, b));
                            if ui
                                .add(Button::new(id).frame(false))
                                .on_hover_text("Show ownership colors")
                                .clicked()
                            {
                                self.paint = Paint::Owners;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.colored_label(
                                    match stage.as_str() {
                                        "accepted" => TEAL,
                                        "failed" => RED,
                                        _ => GRAY,
                                    },
                                    stage,
                                );
                            });
                        });
                    }
                    ui.separator();
                }
                let Some(frame) = self
                    .subject
                    .inspected()
                    .or(self.state.frames.get(self.position()))
                else {
                    if let Some(phase) = self.state.local["phase"].as_str() {
                        ui.label(cap(phase));
                    }
                    return;
                };
                if !frame.issues.is_empty() {
                    ui.label(cap("Review / proposed repairs"));
                    for (n, issue) in frame.issues.iter().enumerate() {
                        ui.label(RichText::new(format!("{}. {issue}", n + 1)).color(RED));
                    }
                    if frame.repair_count > 0 {
                        ui.label(format!(
                            "{} parts changed in the next round.",
                            frame.repair_count
                        ));
                    }
                    if ui.button("Show affected geometry").clicked() {
                        self.paint = Paint::Defects;
                    }
                    ui.separator();
                }
                let count = frame.measures.len();
                if count > 0 {
                    let passed = frame.measures.iter().filter(|m| m.pass).count();
                    ui.label(cap(&format!("Checks    {passed} / {count}")));
                    ui.small("Select a measurement to highlight its parts.");
                    for m in &frame.measures {
                        let p = Paint::Select(m.selector.clone());
                        ui.horizontal(|ui| {
                            dot(ui, if m.pass { TEAL } else { RED });
                            if ui.selectable_label(self.paint == p, &m.label).clicked() {
                                self.paint = if self.paint == p { Paint::Original } else { p };
                            }
                        });
                        ui.label(RichText::new(&m.value).size(12.).color(GRAY));
                    }
                }
            });
    }
}

fn grouped(n: usize) -> String {
    if n < 1000 {
        n.to_string()
    } else {
        format!("{},{:03}", grouped(n / 1000), n % 1000)
    }
}
