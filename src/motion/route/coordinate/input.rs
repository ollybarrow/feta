//! All offsets are absolute from rest. One step advances one frame of travel.
use super::{select, Bounds, Pose, Targets, V};
use crate::model::valid_name;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Request {
    payloads: Vec<Payload>,
    obstacles: Option<Vec<String>>,
    pub clearance: f64,
    pub probe: Option<f64>,
    #[serde(default = "super::super::fps")]
    pub fps: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Payload {
    id: String,
    parts: Vec<String>,
    turn: Option<Turn>,
    waypoints: Vec<Waypoint>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Waypoint {
    angle: Option<f64>,
    offset: V,
    frames: u32,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Turn {
    pub pivot: V,
    pub axis: V,
}

impl Turn {
    fn normalized(mut self) -> Result<Self, String> {
        let size = self.axis.into_iter().map(f64::abs).fold(0., f64::max);
        if size == 0. || size > 1e9 || self.pivot.iter().any(|v| v.abs() > 1e9) {
            return Err("expected a nonzero turn axis and coordinates within ±1e9".into());
        }
        self.axis =
            crate::model::math::unit(self.axis.map(|x| x / size)).ok_or("invalid turn axis")?;
        Ok(self)
    }
}

pub(super) struct Path {
    pub id: String,
    pub parts: BTreeSet<String>,
    pub points: Vec<Pose>,
    pub turn: Option<Turn>,
    pub stops: Vec<usize>,
    pub magnitude: f64,
}

impl Request {
    pub fn parse(input: &Value) -> Result<Self, String> {
        // Serde also accepts positional structs. Keep the wire format unambiguous.
        if !input.is_object()
            || ["probe", "obstacles"]
                .iter()
                .any(|k| input.get(k).is_some_and(Value::is_null))
            || input["payloads"].as_array().is_some_and(|ps| {
                ps.iter().any(|p| {
                    !p.is_object()
                        || p.get("turn").is_some_and(|t| !t.is_object())
                        || p["waypoints"].as_array().is_some_and(|ws| {
                            ws.iter().any(|w| {
                                !w.is_object() || w.get("angle").is_some_and(Value::is_null)
                            })
                        })
                })
            })
        {
            return Err("expected named request, payload and waypoint fields without nulls".into());
        }
        let req: Self = serde_json::from_value(input.clone())
            .map_err(|e| format!("coordination request: {e}"))?;
        if !(2..=4).contains(&req.payloads.len())
            || !(1..=120).contains(&req.fps)
            || !(0.0..=1e9).contains(&req.clearance)
            || req.probe.is_some_and(|p| p < req.clearance)
            || req.obstacles.as_ref().is_some_and(|list| list.len() > 1024)
        {
            return Err("use 2..4 payloads, 1..120 fps, probe >= clearance >= 0 and up to 1024 obstacle selectors".into());
        }
        Ok(req)
    }

    pub fn paths(
        &self,
        targets: &Targets,
        boxes: &BTreeMap<String, Bounds>,
    ) -> Result<(Vec<Path>, BTreeSet<String>), String> {
        let mut ids = BTreeSet::new();
        let mut moving = BTreeSet::new();
        let mut paths = Vec::new();
        for p in &self.payloads {
            if !valid_name(&p.id) || p.id.len() > 100 || !ids.insert(&p.id) {
                return Err("expected unique payload ids of 1..100 bytes without outer spaces or control characters".into());
            }
            if !(1..=1024).contains(&p.parts.len()) || !(1..=16).contains(&p.waypoints.len()) {
                return Err(format!(
                    "{} needs 1..1024 part selectors and 1..16 waypoints",
                    p.id
                ));
            }
            let parts = select(targets, &p.parts)?;
            if !moving.is_disjoint(&parts) {
                return Err("payload selections must be disjoint".into());
            }
            moving.extend(parts.iter().cloned());
            paths.push(p.path(parts)?);
        }
        let fixed = match &self.obstacles {
            Some(list) => select(targets, list)?,
            None => boxes
                .keys()
                .filter(|name| !moving.contains(*name))
                .cloned()
                .collect(),
        };
        if !moving.is_disjoint(&fixed) {
            return Err("payloads and stationary obstacles must be disjoint".into());
        }
        Ok((paths, fixed))
    }
}

impl Payload {
    fn path(&self, parts: BTreeSet<String>) -> Result<Path, String> {
        let turn = self.turn.map(Turn::normalized).transpose()?;
        let mut points = vec![Pose::START];
        let mut stops = Vec::new();
        let mut magnitude =
            turn.map_or(0., |t| t.pivot.into_iter().map(f64::abs).fold(0., f64::max));
        for (i, w) in self.waypoints.iter().enumerate() {
            let from = *points.last().unwrap();
            let angle = w.angle.unwrap_or(0.);
            // Keep the signed hinge arc unambiguous between baked quaternion samples.
            if turn.is_some() != w.angle.is_some()
                || angle.abs() > 3600.
                || (angle - from.angle).abs() > 90. * f64::from(w.frames)
            {
                return Err(format!("{} waypoint {} needs an angle exactly when turn is set, within ±3600° and at most 90° per frame",self.id,i+1));
            }
            if !(1..=240).contains(&w.frames)
                || points.len() + w.frames as usize > 241
                || (w.offset == from.offset && angle == from.angle)
                || w.offset.iter().any(|v| v.abs() > 1e9)
            {
                return Err(format!("{} waypoint {} needs a distinct pose within ±1e9 m and positive travel frames (240 total maximum)",self.id,i+1));
            }
            for k in 1..w.frames {
                let f = f64::from(k) / f64::from(w.frames);
                points.push(Pose {
                    offset: std::array::from_fn(|a| {
                        from.offset[a] + (w.offset[a] - from.offset[a]) * f
                    }),
                    angle: from.angle + (angle - from.angle) * f,
                });
            }
            points.push(Pose {
                offset: w.offset,
                angle,
            });
            stops.push(points.len() - 1);
            magnitude = w.offset.into_iter().map(f64::abs).fold(magnitude, f64::max);
        }
        Ok(Path {
            id: self.id.clone(),
            parts,
            points,
            turn,
            stops,
            magnitude,
        })
    }
}
