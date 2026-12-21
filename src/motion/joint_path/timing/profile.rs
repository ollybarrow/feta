//! Exact extrema of the native smooth easing curve 3u² - 2u³ on each segment.
use super::{json, Limit, Value};

#[derive(Clone, Default, serde::Serialize)]
pub(super) struct Need<'a> {
    #[serde(rename = "required")]
    pub seconds: f64,
    #[serde(rename = "limiter")]
    pub id: Option<&'a str>,
    pub constraint: Option<&'static str>,
}

pub(super) struct Channel<'a> {
    pub index: usize,
    pub values: Vec<f64>,
    id: &'a str,
    limit: &'a Limit,
}

impl<'a> Channel<'a> {
    pub fn new(id: &'a str, limit: &'a Limit, index: usize) -> Self {
        Self {
            index,
            values: Vec::new(),
            id,
            limit,
        }
    }
    pub fn constrain(&self, needs: &mut [Need<'a>]) -> Result<(), String> {
        for (pair, need) in self.values.windows(2).zip(needs) {
            let d = (pair[1] - pair[0]).abs();
            let speed = 1.5 * d / self.limit.speed;
            let accel = (6. * d / self.limit.acceleration).sqrt();
            let seconds = speed.max(accel);
            if !seconds.is_finite() {
                return Err(format!("timing for {} exceeds numeric range", self.id));
            }
            if seconds > need.seconds {
                *need = Need {
                    seconds,
                    id: Some(self.id),
                    constraint: Some(if speed >= accel {
                        "speed"
                    } else {
                        "acceleration"
                    }),
                };
            }
        }
        Ok(())
    }

    pub fn report(&self, times: &[f64], hinge: bool) -> Result<Value, String> {
        let (mut speed, mut acceleration) = (0_f64, 0_f64);
        for (v, t) in self.values.windows(2).zip(times.windows(2)) {
            let d = (v[1] - v[0]).abs();
            let span = t[1] - t[0];
            if !(span > 0. && (t[1] as f32) > (t[0] as f32)) {
                return Err("timed joint keys coincide at glTF precision".into());
            }
            speed = speed.max(1.5 * d / span);
            acceleration = acceleration.max(6. * d / (span * span));
        }
        // Recheck the actual times after accumulating and scaling all legs.
        if speed > self.limit.speed * (1. + 1e-9)
            || acceleration > self.limit.acceleration * (1. + 1e-9)
        {
            return Err(format!("insufficient timing precision for {}", self.id));
        }
        Ok(
            json!({"id":self.id,"kind":if hinge {"hinge"} else {"slider"},
            "values":self.values,"speed":self.limit.speed,"acceleration":self.limit.acceleration,
            "peakSpeed":speed,"peakAcceleration":acceleration}),
        )
    }
}
