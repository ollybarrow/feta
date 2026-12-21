use super::targets::Targets;
use super::{
    clearance::{scan, Surfaces},
    rig::Rig,
    transform::*,
};

use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Check {
    Travel {
        joint: String,
        min: f64,
        max: Option<f64>,
    },
    Attachment {
        a: String,
        b: String,
        anchor: V,
        anchor_b: Option<V>,
        max: f64,
    },
    Displacement {
        part: String,
        point: V,
        axis: V,
        min: f64,
        max: Option<f64>,
    },
    Clearance {
        a: Vec<String>,
        b: Vec<String>,
        min: f64,
        probe: Option<f64>,
    },
    Loop {
        max: f64,
    },
}

fn span(values: impl Iterator<Item = f64>, min: f64, max: Option<f64>) -> Result<Value, String> {
    if min < 0. || max.is_some_and(|m| m < min) {
        return Err("invalid span limits".into());
    }
    let (lo, hi) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
        (lo.min(v), hi.max(v))
    });
    let width = hi - lo;
    let pass = width + 1e-10 >= min && max.is_none_or(|m| width <= m + 1e-10);
    Ok(json!({"pass":pass,"min":min,"max":max,"span":width,"range":[lo,hi]}))
}

pub fn run(s: &Targets<'_>, glb: &[u8], rig: &Rig, checks: &[Check]) -> Result<Vec<Value>, String> {
    let mut reports = vec![];
    let mut surfaces = BTreeMap::new();
    let validate_point = |p: V| {
        if p.iter().any(|v| v.abs() > 1e9) {
            return Err("invalid anchor or displacement point");
        }
        Ok(())
    };
    let owner = |name: &str| {
        if !s.has(name) {
            return Err(format!("expected exact part name {name:?}"));
        }
        Ok(rig.owners.get(name).copied())
    };
    for test in checks {
        let result = match test {
            Check::Travel { joint, min, max } => {
                let i = *rig
                    .index
                    .get(joint)
                    .ok_or_else(|| format!("unknown joint {joint}"))?;
                let mut r = span(rig.states[i].values.iter().copied(), *min, *max)?;
                r["joint"] = json!(joint);
                r["kind"] = json!("travel");
                r
            }
            Check::Displacement {
                part,
                point,
                axis,
                min,
                max,
            } => {
                validate_point(*point)?;
                let n = owner(part)?;
                let dir = unit(*axis).ok_or("expected displacement axis")?;
                let vs = (0..rig.times.len()).map(|i| dot(dir, rig.frame(n, i).point(*point)));
                let mut r = span(vs, *min, *max)?;
                r["part"] = json!(part);
                r["kind"] = json!("displacement");
                r
            }
            Check::Attachment {
                a,
                b,
                anchor,
                anchor_b,
                max,
            } => {
                if *max < 0. || a == b {
                    return Err("expected two distinct parts and nonnegative tolerance".into());
                }
                validate_point(*anchor)?;
                validate_point(anchor_b.unwrap_or(*anchor))?;
                let (left, right) = (owner(a)?, owner(b)?);
                let mut worst = 0.;
                let mut time = 0.;
                for (i, &t) in rig.times.iter().enumerate() {
                    let p = rig.frame(left, i).point(*anchor);
                    let q = rig.frame(right, i).point(anchor_b.unwrap_or(*anchor));
                    let d = len(sub(p, q));
                    if d > worst {
                        worst = d;
                        time = t;
                    }
                }
                json!({"kind":"attachment","a":a,"b":b,"max":max,"pass":worst<=max+1e-10,"distance":worst,"time":time})
            }
            Check::Loop { max } => {
                if *max < 0. {
                    return Err("negative loop tolerance".into());
                }
                let (mut worst, mut id) = (0.0, None);
                for state in &rig.states {
                    let d = state.frames[0].difference(*state.frames.last().unwrap());
                    if d > worst {
                        worst = d;
                        id = Some(&state.track.name);
                    }
                }
                json!({"kind":"loop","max":max,"pass":worst<=max+1e-10,"error":worst,"joint":id})
            }
            Check::Clearance { a, b, min, probe } => {
                surfaces.insert(reports.len(), Surfaces::new(s, a, b, *min, *probe)?);
                Value::Null
            }
        };
        reports.push(result);
    }
    scan(s, glb, rig, surfaces, &mut reports)?;
    Ok(reports)
}
