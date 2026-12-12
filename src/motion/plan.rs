use super::targets::Targets;
use super::transform::{unit, V};
use crate::model::valid_name;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub name: String,
    pub duration: f64,
    pub fps: u32,
    pub joints: Vec<Joint>,
    #[serde(default)]
    pub checks: Vec<super::checks::Check>,
}
#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Hinge,
    Slider,
    Link,
}
#[derive(Deserialize, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Ease {
    #[default]
    Linear,
    Smooth,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drive {
    pub joint: String,
    pub ratio: f64,
    #[serde(default)]
    pub offset: f64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Joint {
    pub id: String,
    pub kind: Kind,
    pub parent: Option<String>,
    #[serde(default)]
    pub parts: Vec<String>,
    #[serde(default)]
    pub except: Vec<String>,
    pub axis: Option<V>,
    pub pivot: Option<V>,
    pub end: Option<V>,
    pub to: Option<String>,
    pub limits: Option<[f64; 2]>,
    #[serde(default)]
    pub keys: Vec<[f64; 2]>,
    #[serde(default)]
    pub ease: Ease,
    pub drive: Option<Drive>,
}
pub fn select(s: &Targets<'_>, selectors: &[String]) -> Result<BTreeSet<String>, String> {
    let mut names = BTreeSet::new();
    for sel in selectors {
        let found = s.select(sel)?;
        if found.is_empty() {
            return Err(format!("empty selection {sel}"));
        }
        names.extend(found);
    }
    Ok(names)
}
impl Joint {
    fn validate(&self, duration: f64) -> Result<(), String> {
        if !valid_name(&self.id) || self.limits.is_some_and(|[lo, hi]| lo > hi) {
            return Err("invalid name or reversed limits".into());
        }
        for p in [self.pivot, self.end, self.axis].into_iter().flatten() {
            if p.iter().any(|v| v.abs() > 1e9) {
                return Err("invalid coordinate".into());
            }
        }
        if self.kind == Kind::Link {
            if self.pivot.is_none()
                || self.end.is_none()
                || self.pivot == self.end
                || self.drive.is_some()
                || !self.keys.is_empty()
                || self.axis.is_some()
                || self.ease != Ease::Linear
            {
                return Err(
                    "link needs distinct pivot/end and follows anchors automatically".into(),
                );
            }
            return Ok(());
        }
        if self.axis.and_then(unit).is_none()
            || (self.kind == Kind::Hinge && self.pivot.is_none())
            || self.to.is_some()
            || self.end.is_some()
        {
            return Err("use nonzero axis, pivot for hinge, end/to only on link".into());
        }
        if self.drive.is_some() {
            if !self.keys.is_empty() || self.ease != Ease::Linear {
                return Err("drive replaces keys and easing".into());
            }
        } else if self.keys.is_empty()
            || self.keys.iter().any(|k| !(0.0..=duration).contains(&k[0]))
            || self.keys.windows(2).any(|w| w[0][0] >= w[1][0])
        {
            return Err("expected increasing [time, value] keys inside clip".into());
        }
        Ok(())
    }
    pub fn sample(&self, t: f64) -> f64 {
        let i = self.keys.partition_point(|key| key[0] < t);
        if i == 0 {
            return self.keys[0][1];
        }
        let [start, a] = self.keys[i - 1];
        let Some(&[end, b]) = self.keys.get(i) else {
            return a;
        };
        let f = (t - start) / (end - start);
        let f = if self.ease == Ease::Smooth {
            f * f * (3. - 2. * f)
        } else {
            f
        };
        a + (b - a) * f
    }
}
impl Plan {
    pub fn prepare(&self) -> Result<(Vec<&Joint>, Vec<f64>), String> {
        if !valid_name(&self.name)
            || !(1..=120).contains(&self.fps)
            || !(0.001..=120.).contains(&self.duration)
            || !(1..=120).contains(&self.joints.len())
            || self.checks.len() > 256
        {
            return Err(
                "expected name, 1..120 fps, 0.001..120 s, 1..120 joints and <=256 checks".into(),
            );
        }
        let mut times = vec![0., self.duration];
        let mut pending = BTreeMap::new();
        for j in &self.joints {
            j.validate(self.duration)
                .map_err(|e| format!("joint {}: {e}", j.id))?;
            times.extend(j.keys.iter().map(|k| k[0]));
            if pending.insert(&j.id, j).is_some() {
                return Err(format!("duplicate joint {}", j.id));
            }
        }
        let times = super::timeline::samples(times, self.fps, self.duration)?;
        if times.len() * pending.len() > 200_000 || times.len() > 16_000 {
            return Err("motion sample budget exceeded".into());
        }
        let mut sorted: Vec<&Joint> = vec![];
        while !pending.is_empty() {
            let id = pending
                .values()
                .find(|j| {
                    [
                        j.parent.as_ref(),
                        j.to.as_ref(),
                        j.drive.as_ref().map(|d| &d.joint),
                    ]
                    .into_iter()
                    .flatten()
                    .all(|dep| sorted.iter().any(|x| &x.id == dep))
                })
                .map(|j| &j.id)
                .ok_or_else(|| format!("missing dependency or cycle among {:?}", pending.keys()))?;
            let j = pending.remove(id).unwrap();
            if sorted
                .iter()
                .any(|x| Some(&x.id) == j.parent.as_ref() && x.kind == Kind::Link)
            {
                return Err("a stretching link cannot parent a joint".into());
            }
            sorted.push(j);
        }
        Ok((sorted, times))
    }
}
