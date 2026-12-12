use super::*;
impl App {
    pub(super) fn header(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new("Feta").size(25.).strong().color(PAPER));
            ui.label(RichText::new("STUDIO").monospace().color(MINT).size(12.));
            ui.add_space(17.);
            let status = &self.state.status;
            if let Some(mode) = status["mode"].as_str().filter(|m| *m != "studio") {
                ui.label(
                    RichText::new(mode.to_uppercase())
                        .monospace()
                        .color(Color32::WHITE),
                );
            }
            if let Some(calls) = status["calls"].as_u64() {
                ui.label(
                    RichText::new(format!("{calls} / {} calls", status["max_calls"])).color(MINT),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let stage = status["phase"]
                    .as_str()
                    .unwrap_or_else(|| status["status"].as_str().unwrap_or("opening"));
                let phase = if self.state.control["cancelled"] == true {
                    "Cancelled"
                } else if self.state.control["paused"] == true {
                    "Pause requested"
                } else {
                    stage
                };
                ui.label(RichText::new(phase.to_uppercase()).color(MINT).strong());
                if let Some(t) = status["elapsed_ms"]
                    .as_u64()
                    .filter(|_| status["status"] != "running")
                {
                    ui.label(
                        RichText::new(format!("{}m {:02}s", t / 60000, (t / 1000) % 60))
                            .color(PAPER),
                    );
                }
                if !self.state.candidates.is_empty() {
                    let was = self.candidate.clone();
                    ComboBox::from_id_salt("team")
                        .selected_text(match &self.candidate {
                            None => {
                                format!("Auto · {}", self.state.candidate.as_deref().unwrap_or("…"))
                            }
                            Some(n) => format!("Design {n}"),
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.candidate, None, "Follow best / latest");
                            for id in &self.state.candidates {
                                let tag = if status["winner"] == *id {
                                    " · Winner"
                                } else {
                                    ""
                                };
                                ui.selectable_value(
                                    &mut self.candidate,
                                    Some(id.clone()),
                                    format!("Design {id}{tag}"),
                                );
                            }
                        });
                    if was != self.candidate {
                        self.next_scan = Instant::now();
                        self.active = None;
                        self.play = None;
                        ui.ctx().request_repaint();
                    }
                }
            });
        });
    }
}

impl App {
    pub(super) fn competition(&self, ui: &mut Ui) {
        let Some(id) = &self.state.candidate else {
            return;
        };
        let status = &self.state.status;
        ui.label(cap(&format!(
            "Design {id}   /   {}",
            self.state.local["phase"]
                .as_str()
                .or(self.state.local["status"].as_str())
                .unwrap_or("Starting")
        )));
        if let Some(candidate) = status["candidates"]
            .as_array()
            .and_then(|rows| rows.iter().find(|c| c["id"] == *id))
        {
            if let Some(focus) = candidate["focus"].as_str() {
                ui.label(focus);
            }
            if let Some(source) = candidate["based_on"].as_str() {
                ui.small(format!("Refinement of design {source}"));
            }
        }
        if let Some(winner) = status["winner"].as_str() {
            ui.label(
                RichText::new(format!("Leading design   {winner}"))
                    .strong()
                    .color(TEAL),
            );
        }
        if let Some(reason) = status["stop_reason"].as_str() {
            ui.small(format!("Stop reason · {}", reason.replace('_', " ")));
        }
        if let Some(comparisons) = status["comparisons"].as_array() {
            for c in comparisons
                .iter()
                .rev()
                .filter(|c| c["a"] == *id || c["b"] == *id)
            {
                let label = format!(
                    "{} vs {}    /    verdict",
                    c["a"].as_str().unwrap_or("?"),
                    c["b"].as_str().unwrap_or("?")
                );
                ui.collapsing(label, |ui| {
                    if let Some(reason) = c["decision"]["reason"].as_str().or(c["error"].as_str()) {
                        ui.label(reason);
                    } else if c["identical_exports"] == true {
                        ui.label("The exports were identical.");
                    }
                    if let Some(notes) = c["decision"]["refinements"].as_array() {
                        for note in notes.iter().filter_map(|v| v.as_str()) {
                            ui.label(format!("• {note}"));
                        }
                    }
                });
            }
        }
        ui.separator();
    }
}
