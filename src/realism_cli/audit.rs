//! Advisory checks on opaque sRGB render frames, before encoding.
use serde_json::{json, Value};

type Rgb = [f32; 3];
struct Sample {
    tiles: [Rgb; 64],
    mean: Rgb,
}

fn sample([w, h]: [usize; 2], rgba: &[[u8; 4]]) -> Sample {
    // Sample a 32 × 32 grid at cell centres. Pool 4 × 4 patches to suppress
    // edge motion while retaining local flashes that cancel in a global mean.
    let mut tiles = [[0.; 3]; 64];
    let mut mean = [0.; 3];
    for y in 0..32 {
        for x in 0..32 {
            let pixel = rgba[((2 * y + 1) * h / 64) * w + (2 * x + 1) * w / 64];
            let tile = &mut tiles[(y / 4) * 8 + x / 4];
            for k in 0..3 {
                tile[k] += pixel[k] as f32 / 16.;
                mean[k] += pixel[k] as f32 / 1024.;
            }
        }
    }
    Sample { tiles, mean }
}

fn flicker(a: &Sample, b: &Sample, c: &Sample) -> f32 {
    // Distance outside the range of both neighbours. A monotonic fade
    // contributes zero even when the camera's easing is nonlinear.
    let mut sum = 0.;
    for i in 0..64 {
        let mut peak = 0_f32;
        for k in 0..3 {
            let (x, y, z) = (a.tiles[i][k], b.tiles[i][k], c.tiles[i][k]);
            peak = peak.max((y - x.max(z)).max(x.min(z) - y));
        }
        sum += peak;
    }
    sum / 64.
}

fn luma([r, g, b]: Rgb) -> f32 {
    r * 0.2126 + g * 0.7152 + b * 0.0722
}

fn tint([r, g, b]: Rgb, [x, y, z]: Rgb) -> f32 {
    // Change in channel balance ignores a uniform brightness offset.
    let (r, g, b) = (r - x, g - y, b - z);
    r.max(g).max(b) - r.min(g).min(b)
}

#[derive(Default)]
struct Check {
    kind: &'static str,
    threshold: f32,
    score: f32,
    frame: usize,
    count: usize,
}

impl Check {
    fn new(kind: &'static str, threshold: f32) -> Self {
        Self {
            kind,
            threshold,
            ..Self::default()
        }
    }

    fn record(&mut self, frame: usize, score: f32) {
        if score >= self.threshold {
            self.count += 1;
        }
        if score > self.score {
            self.score = score;
            self.frame = frame;
        }
    }
}

#[derive(Default)]
pub(super) struct Audit {
    size: [usize; 2],
    cuts: Vec<usize>,
    frames: usize,
    comparisons: usize,
    triplets: usize,
    first: Rgb,
    older: Option<Sample>,
    previous: Option<Sample>,
    flash: Check,
    exposure: Check,
    drift: Check,
}

impl Audit {
    pub(super) fn new(size: [usize; 2], shots: &[usize]) -> Self {
        let mut offset = 0;
        let mut cuts = Vec::new();
        for &length in shots {
            offset += length;
            cuts.push(offset);
        }
        Self {
            size,
            cuts,
            flash: Check::new("flicker", 12.),
            exposure: Check::new("exposure_jump", 45.),
            drift: Check::new("color_drift", 72.),
            ..Self::default()
        }
    }

    pub(super) fn observe(&mut self, index: usize, rgba: &[[u8; 4]]) {
        let current = sample(self.size, rgba);
        self.frames += 1;
        if self.cuts.binary_search(&index).is_ok() {
            self.older = None;
            self.previous = None;
        }
        if let Some(last) = self.previous.take() {
            self.comparisons += 1;
            self.exposure
                .record(index, (luma(last.mean) - luma(current.mean)).abs());
            let drift = tint(self.first, current.mean).max(tint(last.mean, current.mean));
            self.drift.record(index, drift);
            if let Some(a) = self.older.take() {
                self.triplets += 1;
                self.flash.record(index - 1, flicker(&a, &last, &current));
            }
            self.older = Some(last);
        } else {
            self.first = current.mean;
        }
        self.previous = Some(current);
    }

    pub(super) fn report(&self) -> Value {
        let mut warnings = Vec::new();
        for check in [&self.flash, &self.exposure, &self.drift] {
            if check.count > 0 {
                warnings.push(
                    json!({"kind":check.kind,"frame":check.frame,"score":check.score,
                    "threshold":check.threshold,"count":check.count}),
                );
            }
        }
        json!({"frames":self.frames,"comparisons":self.comparisons,"triplets":self.triplets,
            "warnings":warnings})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_reset_both_history_and_tint_baseline() {
        let mut audit = Audit::new([1, 1], &[1, 1, 12]);
        audit.observe(0, &[[255, 0, 0, 255]]);
        audit.observe(1, &[[255; 4]]);
        for i in 0..12 {
            audit.observe(i + 2, &[[i as u8 * 20; 4]]);
        }
        let report = audit.report();
        assert_eq!(report["comparisons"], 11);
        assert_eq!(report["triplets"], 10);
        assert_eq!(report["warnings"], json!([]));
    }

    #[test]
    fn flash_with_unchanged_mean_points_to_middle_frame() {
        let mut audit = Audit::new([2, 1], &[3]);
        let mut row = [[0; 4], [255; 4]];
        for i in 0..3 {
            audit.observe(i, &row);
            row.reverse();
        }
        let warnings = &audit.report()["warnings"];
        assert_eq!(warnings.as_array().unwrap().len(), 1);
        assert_eq!(warnings[0]["kind"], "flicker");
        assert_eq!(warnings[0]["frame"], 1);
    }

    #[test]
    fn exposure_step_then_gradual_colour_drift() {
        let mut audit = Audit::new([1, 1], &[7]);
        audit.observe(0, &[[0; 4]]);
        for i in 1..7 {
            audit.observe(i, &[[100 + i as u8 * 15, 100, 100, 255]]);
        }
        let warnings = &audit.report()["warnings"];
        assert_eq!(warnings[0]["kind"], "exposure_jump");
        assert_eq!(warnings[0]["frame"], 1);
        assert_eq!(warnings[1]["kind"], "color_drift");
        assert_eq!(warnings[1]["count"], 2);
    }
}
