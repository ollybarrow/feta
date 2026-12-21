//! Resolve all names, timing and typography before requesting reference edits or encoding.
use super::{typeface::Card, Plan, Video};
use crate::inspect::Background;
use ab_glyph::FontRef;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Script {
    #[serde(default = "orange")]
    accent: String,
    cues: Vec<Cue>,
}

fn orange() -> String {
    "#FF5829".into()
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Slot {
    TopLeft,
    MiddleLeft,
    BottomLeft,
    TopRight,
    MiddleRight,
    BottomRight,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Cue {
    pub part: String,
    pub text: String,
    pub detail: Option<String>,
    pub slot: Slot,
    pub start: usize,
    pub end: usize,
    #[serde(default)]
    pub fade: usize,
}

impl Cue {
    pub fn opacity(&self, frame: usize) -> f32 {
        let steps = (frame - self.start + 1).min(self.end - frame);
        (steps as f32 / (self.fade + 1) as f32).min(1.)
    }
}

pub(super) struct Label {
    pub cue: Cue,
    pub part: usize,
    pub card: Card,
}

impl Video {
    /// Replace the entire callout timeline only when every cue is valid.
    pub fn set_callouts(&mut self, value: &Value) -> Result<(), String> {
        let cues = value
            .get("cues")
            .and_then(Value::as_array)
            .ok_or("expected a callout plan with a cues array")?;
        if !(1..=128).contains(&cues.len()) || !cues.iter().all(Value::is_object) {
            return Err("expected 1..128 callout cue objects".into());
        }
        if self.size.iter().any(|&n| n < 240) {
            return Err("callouts require both frame dimensions to be at least 240 pixels".into());
        }
        let script: Script = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
        let Ok(Background::Solid(accent)) = script.accent.parse() else {
            return Err("callout accent must be #RRGGBB".into());
        };
        let font = FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT)
            .map_err(|_| "invalid bundled font")?;
        let mut labels: Vec<Label> = Vec::new();
        for (i, cue) in script.cues.into_iter().enumerate() {
            if cue.start >= cue.end || cue.end > self.frame_count() {
                return Err(format!(
                    "callout {i}: expected 0 <= start < end <= {}",
                    self.frame_count()
                ));
            }
            if cue.fade > (cue.end - cue.start) / 2 {
                return Err(format!(
                    "callout {i}: fade cannot exceed half the cue duration"
                ));
            }
            if cues[i].get("detail").is_some_and(Value::is_null) {
                return Err(format!("callout {i}: omit detail or supply text"));
            }
            let mut matches = self
                .world
                .meshes
                .iter()
                .enumerate()
                .filter(|(_, m)| m.name == cue.part);
            let (part, _) = matches
                .next()
                .ok_or_else(|| format!("unknown callout part {:?}", cue.part))?;
            if cue.part.trim().is_empty() || matches.next().is_some() {
                return Err(format!("empty or ambiguous callout part {:?}", cue.part));
            }
            for (j, label) in labels.iter().enumerate() {
                if cue.start < label.cue.end
                    && cue.end > label.cue.start
                    && (cue.slot == label.cue.slot || part == label.part)
                {
                    return Err(format!(
                        "callouts {j} and {i} overlap on the same slot or part"
                    ));
                }
            }
            let card =
                Card::layout(&font, &cue, self.size).map_err(|e| format!("callout {i}: {e}"))?;
            labels.push(Label { cue, part, card });
        }
        self.callouts = Some(Plan {
            labels,
            accent,
            font,
        });
        Ok(())
    }
}
