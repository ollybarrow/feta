//! Prefer moving just beyond a projected occluder edge. These offsets are
//! search hints only. Every trial must pass the actual sampled image checks.
use super::{Fault, Session};
use crate::semantic::Transform;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Move {
    pub part: String,
    axis: Axis,
    min_mm: f64,
    max_mm: f64,
    step_mm: f64,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Axis {
    X,
    Y,
    Z,
}

impl Move {
    // Ranges are signed millimetre offsets from the original model, on a
    // grid anchored at zero. Never round an ineligible offset into bounds.
    pub fn validate(&self, s: &Session) -> Result<(), Fault> {
        if s.part(&self.part).is_none() {
            return Err(format!("unknown movable part {:?}", self.part).into());
        }
        if !(1e-6..=1e6).contains(&self.step_mm)
            || !(-1e6..=self.max_mm).contains(&self.min_mm)
            || self.max_mm > 1e6
        {
            return Err("invalid move range or stepMm".into());
        }
        let (lo, hi) = self.ticks();
        if lo > hi || (lo == 0 && hi == 0) {
            return Err("move range must allow a nonzero multiple of stepMm".into());
        }
        Ok(())
    }

    fn ticks(&self) -> (i64, i64) {
        // Decimal inputs such as 0.3 and 0.1 may differ from their exact
        // grid ratio by an ulp. Clamp the applied offset to the input bounds.
        let lo = (self.min_mm / self.step_mm).next_down().ceil() as i64;
        let hi = (self.max_mm / self.step_mm).next_up().floor() as i64;
        (lo, hi)
    }

    pub fn patch(&self, s: &Session, mm: f64) -> Result<Value, Fault> {
        let shape = &s.part(&self.part).ok_or("missing movable part")?.shape;
        let mut moved = shape.clone();
        let mut offset = [0.; 3];
        offset[self.axis as usize] = mm / 1000.;
        Transform {
            scale: 1.,
            pivot: [0.; 3],
            offset,
        }
        .apply(&mut moved);
        let original = serde_json::to_value(shape)?;
        let mut fields = serde_json::to_value(moved)?;
        fields
            .as_object_mut()
            .unwrap()
            .retain(|k, v| original[k.as_str()] != *v);
        Ok(json!({"shape":fields}))
    }

    pub fn offsets(&self, review: &Value, budget: usize) -> Result<Vec<f64>, Fault> {
        let parts = review["parts"]
            .as_array()
            .ok_or("missing visual part evidence")?;
        let mover = parts
            .iter()
            .find(|p| p["name"] == self.part)
            .ok_or("missing movable part")?;
        let Some(mobile) = rect(mover) else {
            return Ok(vec![]);
        };
        let rate = self.step_mm * review["size"].as_f64().unwrap()
            / (1000. * review["frameWidthM"].as_f64().unwrap());
        let direction = screen(review["view"].as_str().unwrap(), self.axis);
        let (lo, hi) = self.ticks();
        let mut ticks = Vec::new();
        let mut implicated = false;
        for other in parts {
            if !pair(review, mover, other) && !pair(review, other, mover) {
                continue;
            }
            implicated = true;
            let Some(fixed) = rect(other) else { continue };
            for i in 0..2 {
                let delta = direction[i] * rate;
                if delta == 0. {
                    continue;
                }
                // Leave one pixel of space beyond each bounding box.
                let a = fixed[i] - mobile[i] - mobile[i + 2] - 1.;
                let b = fixed[i] + fixed[i + 2] - mobile[i] + 1.;
                for d in [a, b] {
                    let t = (d / delta).abs().ceil().copysign(d / delta) as i64;
                    ticks.push(t.clamp(lo, hi));
                }
            }
        }
        if !implicated {
            return Ok(vec![]);
        }
        ticks.sort_unstable_by_key(|k| (k.abs(), *k));
        ticks.dedup();
        // Even a tiny step on a long permitted stroke costs at most the
        // requested number of reviews. Try limits and distribute the rest.
        ticks.extend([lo, hi]);
        for n in 1..=budget as i64 {
            ticks.push(lo + (hi - lo) * n / (budget as i64 + 1));
        }
        for n in 1..=budget as i64 {
            ticks.extend([n.clamp(lo, hi), (-n).clamp(lo, hi), lo + n, hi - n]);
        }
        let mut result = Vec::new();
        for tick in ticks {
            if tick < lo || tick > hi {
                continue;
            }
            let mm = (tick as f64 * self.step_mm).clamp(self.min_mm, self.max_mm);
            if tick != 0 && !result.contains(&mm) {
                result.push(mm);
                if result.len() == budget {
                    break;
                }
            }
        }
        Ok(result)
    }
}

fn pair(review: &Value, behind: &Value, front: &Value) -> bool {
    behind["required"] == true
        && review["issues"].as_array().is_some_and(|v| {
            v.iter()
                .any(|issue| issue["severity"] == "error" && issue["part"] == behind["name"])
        })
        && behind["blockers"]
            .as_array()
            .is_some_and(|v| v.iter().any(|b| b["name"] == front["name"]))
}
fn rect(p: &Value) -> Option<[f64; 4]> {
    serde_json::from_value(p["projectedBounds"].clone()).ok()
}

// Horizontal and downward components of a positive unit translation in
// each named camera, using the same orientation as visual_review.
fn screen(view: &str, axis: Axis) -> [f64; 2] {
    let [x, y, z] = std::array::from_fn(|i| if i == axis as usize { 1. } else { 0. });
    match view {
        "front" => [x, -y],
        "rear" => [-x, -y],
        "top" => [x, z],
        "bottom" => [x, -z],
        "side" => [-z, -y],
        "left" => [z, -y],
        _ => [(x - z) / 2f64.sqrt(), (x + z - 2. * y) / 6f64.sqrt()],
    }
}
