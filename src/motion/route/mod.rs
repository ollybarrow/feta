//! Plan straight or detoured rigid translations over the original selection.
mod keys;
mod search;
mod space;
#[cfg(test)]
mod tests;
use super::{plan::select, transform::V, Targets};
use crate::{
    glb,
    inspect::{self, import::Imported},
    project::{self, Snapshot},
};
use serde::Deserialize;
use serde_json::{json, Value};
use space::{Bounds, Budget, Wall};
use std::collections::{BTreeMap, BTreeSet};

pub struct Route {
    pub motion: Value,
    pub report: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    parts: Vec<String>,
    obstacles: Option<Vec<String>>,
    waypoints: Vec<V>,
    bounds: Option<[V; 2]>,
    clearance: f64,
    #[serde(default = "duration")]
    duration: f64,
    #[serde(default = "fps")]
    fps: u32,
}
fn duration() -> f64 {
    3.
}
fn fps() -> u32 {
    24
}

impl Request {
    fn parse(input: &Value) -> Result<Self, String> {
        if !input.is_object()
            || input.get("obstacles").is_some_and(Value::is_null)
            || input.get("bounds").is_some_and(Value::is_null)
        {
            return Err("expected a route request with no null fields".into());
        }
        let r: Self =
            serde_json::from_value(input.clone()).map_err(|e| format!("route request: {e}"))?;
        if r.parts.is_empty()
            || r.parts.len() > 1024
            || r.obstacles
                .as_ref()
                .is_some_and(|v| v.is_empty() || v.len() > 1024)
        {
            return Err("use 1..1024 selectors per route selection".into());
        }
        if !(1..=16).contains(&r.waypoints.len())
            || !(0.0..=1e9).contains(&r.clearance)
            || !(1..=120).contains(&r.fps)
            || !(0.001..=120.).contains(&r.duration)
        {
            return Err("expected 1..16 waypoints, nonnegative clearance, 1..120 fps and 0.001..120 seconds".into());
        }
        Ok(r)
    }
}

/// Conservatively include the input mesh and the decoded Packed mesh used for
/// native animation. A quantized edge can shift slightly in either direction.
pub fn native(source: &Snapshot, input: &Value) -> Result<Route, String> {
    let req = Request::parse(input)?;
    let session = project::portable_session(source)?;
    let meshes = session.meshes();
    let mut boxes = BTreeMap::new();
    for m in &meshes {
        boxes.insert(m.name.clone(), Bounds::mesh(m)?);
    }
    for p in inspect::bounds_from_bytes(glb::packed(&meshes)?)? {
        let b = boxes.get_mut(&p.name).ok_or("unknown packed mesh")?;
        b.include(p.min.map(f64::from));
        b.include(p.max.map(f64::from));
    }
    solve(req, Targets::Native(source), boxes)
}

pub fn imported(source: &Imported, input: &Value) -> Result<Route, String> {
    let req = Request::parse(input)?;
    let mut boxes = BTreeMap::new();
    for m in &source.meshes {
        boxes.insert(m.name.clone(), Bounds::mesh(m)?);
    }
    let targets = Targets::Imported(source.meshes.iter().map(|m| (m.name.as_str(), m)).collect());
    solve(req, targets, boxes)
}

fn solve(req: Request, targets: Targets, boxes: BTreeMap<String, Bounds>) -> Result<Route, String> {
    let moving = select(&targets, &req.parts)?;
    let obstacles = match &req.obstacles {
        Some(list) => select(&targets, list)?,
        None => boxes
            .keys()
            .filter(|k| !moving.contains(*k))
            .cloned()
            .collect::<BTreeSet<_>>(),
    };
    if !moving.is_disjoint(&obstacles) || moving.len() * obstacles.len() > 32768 {
        return Err(
            "use disjoint moving and obstacle selections with at most 32768 part pairs".into(),
        );
    }
    let [lo, hi] = req.bounds.unwrap_or([[-1e9; 3], [1e9; 3]]);
    let limits = Bounds { lo, hi };
    if !limits.contains([0.; 3]) || limits.magnitude() > 1e9 {
        return Err("route bounds must include the origin and stay within ±1e9 m".into());
    }
    let scale = req
        .waypoints
        .iter()
        .flatten()
        .map(|v| v.abs())
        .fold(req.clearance, f64::max);
    // Keep roundoff local. Distant scenery must not inflate a tight fit here.
    let margin = |s: f64| (16. * f64::from(f32::EPSILON) * s).max(1e-9);
    let pad = margin(scale);
    let mut max_guard = 0_f64;
    let mut walls = vec![];
    for m in &moving {
        let payload = *boxes.get(m).ok_or("missing payload geometry")?;
        for o in &obstacles {
            let fixed = *boxes.get(o).ok_or("missing obstacle geometry")?;
            let guard = margin(scale.max(payload.magnitude()).max(fixed.magnitude()));
            max_guard = max_guard.max(guard);
            let bounds = fixed.forbidden(payload, req.clearance + guard);
            walls.push(Wall {
                moving: m,
                fixed: o,
                bounds,
            });
        }
    }
    let mut budget = Budget {
        probes: 0,
        expanded: 0,
    };
    let mut path = vec![[0.; 3]];
    let mut stops = vec![];
    let mut blocks = vec![];
    let mut a = [0.; 3];
    for (i, b) in std::iter::once(a)
        .chain(req.waypoints.iter().copied())
        .enumerate()
    {
        if !limits.contains(b) {
            return Err(format!("waypoint {i} outside offset bounds"));
        }
        if let Some(w) = walls.iter().find(|w| w.bounds.contains(b)) {
            return Err(format!(
                "waypoint {i} blocked at {:?} and {:?}",
                w.moving, w.fixed
            ));
        }
        if i == 0 {
            continue;
        }
        if a == b {
            return Err(format!("waypoint {i} repeats the preceding offset"));
        }
        if let Some(k) = budget.first(&walls, a, b)? {
            blocks.push(json!({"leg":i,"moving":walls[k].moving,"obstacle":walls[k].fixed}));
        }
        let leg = search::leg(a, b, limits, &walls, pad, &mut budget)
            .map_err(|e| format!("leg {i}: {e}"))?;
        path.extend_from_slice(&leg[1..]);
        stops.push(path.len() - 1);
        a = b;
    }
    let report = json!({"method":"swept_aabb","units":"metres","clearance":req.clearance,
        "maxGuard":max_guard,"moving":moving,"obstacles":obstacles,"direct":blocks.is_empty(),
        "blockedLegs":blocks,"waypointIndices":stops,"bounds":[lo,hi],"expanded":budget.expanded});
    keys::build(&req, &path, &moving, &obstacles, pad, report)
}
