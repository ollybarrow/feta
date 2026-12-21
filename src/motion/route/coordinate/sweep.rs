//! A moving pair is stationary in the second payload's frame. Cast the
//! relative segment against each expanded part box, including both endpoints.
use super::{Bounds, Path, Request, State, V};
use crate::motion::{route::space::Wall, transform::sub};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Sweep<'a> {
    i: usize,
    j: usize,
    a: &'a [V],
    b: &'a [V],
    walls: Vec<Wall<'a>>,
    cache: Vec<u8>,
}

#[derive(Default)]
pub(super) struct Stats {
    pub pairs: usize,
    pub tests: usize,
    pub guard: f64,
    pub expanded: usize,
}

impl Stats {
    fn count(&mut self, n: usize) -> Result<(), String> {
        self.tests += n;
        if self.tests > 12_000_000 {
            return Err(
                "coordination sweep budget exceeded, narrow the selections or reduce travel frames"
                    .into(),
            );
        }
        Ok(())
    }

    fn walls<'a>(
        &mut self,
        boxes: &BTreeMap<String, Bounds>,
        path: &'a Path,
        others: &'a BTreeSet<String>,
        scale: f64,
        gap: f64,
    ) -> Result<Vec<Wall<'a>>, String> {
        self.pairs += path.parts.len() * others.len();
        if self.pairs > 32768 {
            return Err("coordinate at most 32768 selected part pairs".into());
        }
        let mut walls = Vec::new();
        for m in &path.parts {
            let left = boxes.get(m).ok_or("missing payload geometry")?;
            for o in others {
                let right = boxes.get(o).ok_or("missing obstacle geometry")?;
                let size = scale
                    .max(path.magnitude)
                    .max(gap)
                    .max(left.magnitude())
                    .max(right.magnitude());
                // Allow for f32 translation on both moving parts, in addition
                // to the native/Packed union used for each rest box.
                let guard = (32. * f64::from(f32::EPSILON) * size).max(1e-9);
                self.guard = self.guard.max(guard);
                walls.push(Wall {
                    moving: m,
                    fixed: o,
                    bounds: right.forbidden(*left, gap + guard),
                });
            }
        }
        Ok(walls)
    }
}

pub(super) fn prepare<'a>(
    paths: &'a [Path],
    fixed: &'a BTreeSet<String>,
    boxes: &BTreeMap<String, Bounds>,
    req: &Request,
    stats: &mut Stats,
) -> Result<Vec<Sweep<'a>>, String> {
    let mut pairs = Vec::new();
    for (i, a) in paths.iter().enumerate() {
        let walls = stats.walls(boxes, a, fixed, 0., req.clearance)?;
        let mut start = 0;
        for (leg, &stop) in a.stops.iter().enumerate() {
            stats.count(walls.len())?;
            if let Some(w) = walls
                .iter()
                .find(|w| w.bounds.entry(a.points[start], a.points[stop]).is_some())
            {
                return Err(format!("{} leg {} blocked at {:?} and stationary {:?}, change the path or use route-motion",a.id,leg+1,w.moving,w.fixed));
            }
            start = stop;
        }
        for (j, b) in paths.iter().enumerate().skip(i + 1) {
            let walls = stats.walls(boxes, a, &b.parts, b.magnitude, req.clearance)?;
            let pair = Sweep {
                i,
                j,
                a: &a.points,
                b: &b.points,
                walls,
                cache: vec![0; 4 * a.points.len() * b.points.len()],
            };
            for (name, p) in [
                ("start", [0.; 3]),
                (
                    "finish",
                    sub(*a.points.last().unwrap(), *b.points.last().unwrap()),
                ),
            ] {
                if let Some(w) = pair.walls.iter().find(|w| w.bounds.contains(p)) {
                    return Err(format!(
                        "blocked {name} between {:?} and {:?}",
                        w.moving, w.fixed
                    ));
                }
            }
            pairs.push(pair);
        }
    }
    Ok(pairs)
}

impl Sweep<'_> {
    fn relative(&self, s: State) -> V {
        sub(self.a[s[self.i]], self.b[s[self.j]])
    }
    // Irrespective of what other payloads do, each pair has only four
    // advance/wait combinations at a given pair of progress coordinates.
    pub fn clear(&mut self, from: State, to: State, stats: &mut Stats) -> Result<bool, String> {
        let action = 2 * (to[self.i] - from[self.i]) + to[self.j] - from[self.j];
        if action == 0 {
            return Ok(true);
        }
        let index = 4 * (from[self.i] * self.b.len() + from[self.j]) + action;
        if self.cache[index] == 0 {
            stats.count(self.walls.len())?;
            let (a, b) = (self.relative(from), self.relative(to));
            let blocked = self.walls.iter().any(|w| w.bounds.entry(a, b).is_some());
            self.cache[index] = if blocked { 2 } else { 1 };
        }
        Ok(self.cache[index] == 1)
    }

    pub fn first_conflict(
        &self,
        steps: &[State],
        stats: &mut Stats,
    ) -> Result<Option<Value>, String> {
        for (frame, edge) in steps.windows(2).enumerate() {
            let (a, b) = (self.relative(edge[0]), self.relative(edge[1]));
            stats.count(self.walls.len())?;
            if let Some((t, w)) = self
                .walls
                .iter()
                .filter_map(|w| w.bounds.entry(a, b).map(|t| (t, w)))
                .min_by(|x, y| x.0.total_cmp(&y.0))
            {
                return Ok(Some(
                    json!({"a":w.moving,"b":w.fixed,"frame":frame as f64+t}),
                ));
            }
        }
        Ok(None)
    }
}
