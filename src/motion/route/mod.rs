//! Plan a sequence of rigid slides and optional turns over the original selection.
mod arc;
pub mod coordinate;
mod grid;
mod keys;
mod layers;
mod search;
mod space;
#[cfg(test)]
mod tests;
mod turn;
use super::{plan::select, transform::V, Targets};
use crate::{
    glb,
    inspect::{self, import::Imported},
    project::{self, Snapshot},
};
use layers::Layers;
use serde::Deserialize;
use serde_json::{json, Value};
pub(super) use space::Bounds;
use space::Budget;
use std::collections::{BTreeMap, BTreeSet};
use turn::{Pose, Turn};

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
    turn: Option<Turn>,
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
            || input
                .pointer("/turn/atWaypoints")
                .is_some_and(Value::is_null)
            || input.get("bounds").is_some_and(Value::is_null)
        {
            return Err("expected a route request with no null fields".into());
        }
        if input.get("turn").is_some_and(|t| !t.is_object()) {
            return Err("expected a turn object with axis, pivot and angles".into());
        }
        let mut r: Self =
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
        if let Some(t) = &mut r.turn {
            t.prepare(r.waypoints.len())?;
        }
        Ok(r)
    }
}

/// Conservatively include the input mesh and the decoded Packed mesh used for
/// native animation. A quantized edge can shift slightly in either direction.
pub fn native(source: &Snapshot, input: &Value) -> Result<Route, String> {
    let req = Request::parse(input)?;
    solve(req, Targets::Native(source), native_bounds(source)?)
}

pub(super) fn native_bounds(source: &Snapshot) -> Result<BTreeMap<String, Bounds>, String> {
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
    Ok(boxes)
}

pub fn imported(source: &Imported, input: &Value) -> Result<Route, String> {
    let req = Request::parse(input)?;
    let (targets, boxes) = imported_bounds(source)?;
    solve(req, targets, boxes)
}

pub(super) fn imported_bounds(
    source: &Imported,
) -> Result<(Targets<'_>, BTreeMap<String, Bounds>), String> {
    let mut boxes = BTreeMap::new();
    for m in &source.meshes {
        boxes.insert(m.name.clone(), Bounds::mesh(m)?);
    }
    let targets = Targets::Imported(source.meshes.iter().map(|m| (m.name.as_str(), m)).collect());
    Ok((targets, boxes))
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
    let layers = Layers::new(&req, &boxes, &moving, &obstacles, limits)?;
    let mut budget = Budget {
        probes: 0,
        expanded: 0,
    };
    let mut path = vec![Pose::START];
    let mut stops = vec![];
    let mut blocks = vec![];
    let mut a = layers.node([0.; 3], 0.);
    for (i, offset) in std::iter::once([0.; 3])
        .chain(req.waypoints.iter().copied())
        .enumerate()
    {
        if !limits.contains(offset) {
            return Err(format!("waypoint {i} outside offset bounds"));
        }
        let angle = if i == 0 {
            0.
        } else {
            req.turn.as_ref().map_or(0., |t| t.goal(i - 1))
        };
        let b = layers.node(offset, angle);
        if let Some(w) = layers.slides[b.layer]
            .iter()
            .find(|w| w.bounds.contains(offset))
        {
            return Err(format!(
                "waypoint {i} blocked at {:?} and {:?}",
                w.moving, w.fixed
            ));
        }
        if i == 0 {
            continue;
        }
        if a == b {
            return Err(format!("waypoint {i} repeats the preceding pose"));
        }
        let leg = search::leg(a, b, &layers, &mut budget).map_err(|e| format!("leg {i}: {e}"))?;
        if let Some(hit) = leg.blocked {
            blocks.push(json!({"leg":i,"moving":hit.moving,"obstacle":hit.fixed}));
        }
        for &node in &leg.path[1..] {
            layers.pose(node).append(&mut path);
        }
        stops.push(path.len() - 1);
        a = b;
    }
    let report = json!({"method":"swept_aabb","units":"metres","clearance":req.clearance,
        "maxGuard":layers.max_guard,"moving":moving,"obstacles":obstacles,"direct":blocks.is_empty(),
        "blockedLegs":blocks,"waypointIndices":stops,"bounds":[lo,hi],"expanded":budget.expanded});
    keys::build(&req, &path, &moving, &obstacles, &layers, report)
}
