//! Each cut has an integer duration. Camera keys are [yaw degrees, pitch degrees, zoom].
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Storyboard {
    pub fps: u32,
    pub size: [usize; 2],
    pub shots: Vec<Shot>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub frames: usize,
    pub from: [f32; 3],
    pub to: [f32; 3],
    #[serde(default)]
    pub easing: Easing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    #[serde(default = "center")]
    pub anchor: [f32; 2],
    #[serde(default = "studio")]
    pub background: String,
}

fn center() -> [f32; 2] {
    [0.5, 0.5]
}
fn studio() -> String {
    "studio".into()
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Easing {
    #[default]
    Smooth,
    Linear,
}

impl Shot {
    pub(super) fn key(&self, index: usize) -> [f32; 3] {
        let span = self.to[0] - self.from[0];
        let loops = matches!(self.easing, Easing::Linear)
            && span != 0.
            && span % 360. == 0.
            && self.from[1..] == self.to[1..];
        // The start of the next cycle is also the end of a full turn.
        let steps = if loops { self.frames } else { self.frames - 1 };
        let t = index as f32 / steps.max(1) as f32;
        let t = match self.easing {
            Easing::Linear => t,
            Easing::Smooth => t * t * (3. - 2. * t),
        };
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * t)
    }

    fn validate(&self) -> Result<(), String> {
        if self.frames == 0 || self.frames > 36_000 {
            return Err("expected 1..36000 frames per shot".into());
        }
        for [yaw, pitch, zoom] in [self.from, self.to] {
            if !(-3600.0..=3600.).contains(&yaw)
                || !(-89.9..=89.9).contains(&pitch)
                || !(0.1..=20.).contains(&zoom)
            {
                return Err("expected yaw ±3600°, pitch ±89.9° and zoom 0.1..20".into());
            }
        }
        if !self.anchor.iter().all(|v| (0.0..=1.).contains(v)) {
            return Err("anchor coordinates must be in 0..1".into());
        }
        if self.focus.as_ref().is_some_and(|s| s.trim().is_empty()) {
            return Err("expected a nonempty part name for focus".into());
        }
        if self
            .background
            .parse::<super::Background>()?
            .is_transparent()
        {
            return Err("video requires an opaque background".into());
        }
        Ok(())
    }
}

impl Storyboard {
    pub fn validate(&self) -> Result<usize, String> {
        if !(1..=60).contains(&self.fps) || !(1..=128).contains(&self.shots.len()) {
            return Err("expected 1..60 fps and 1..128 shots".into());
        }
        if !self
            .size
            .iter()
            .all(|&n| (64..=4096).contains(&n) && n.is_multiple_of(2))
            || self.size[0] * self.size[1] > 4096 * 2160
        {
            return Err("use even video dimensions from 64 to 4096, up to 4096×2160 pixels".into());
        }
        let mut total = 0;
        for (i, shot) in self.shots.iter().enumerate() {
            shot.validate()
                .map_err(|e| format!("shot {}: {e}", i + 1))?;
            total += shot.frames;
        }
        if total > self.fps as usize * 600 {
            return Err("video exceeds ten minutes".into());
        }
        Ok(total)
    }
}
