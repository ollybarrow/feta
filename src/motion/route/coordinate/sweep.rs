//! Validate fixed obstacles once per route, then memoize moving pairs on
//! the shared frame clock. A waiting payload keeps its orientation.
use super::{contact::Contact, Bounds, Path, Pose, Request, State};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Sweep<'a> {
    i: usize,
    j: usize,
    a: &'a [Pose],
    b: &'a [Pose],
    contact: Contact<'a>,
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
    pub(super) fn count(&mut self, n: usize) -> Result<(), String> {
        self.tests += n;
        if self.tests > 12_000_000 {
            return Err(
                "coordination sweep budget exceeded, narrow the selections or reduce travel frames"
                    .into(),
            );
        }
        Ok(())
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
        if !fixed.is_empty() {
            let stationary = Contact::new(boxes, a, None, fixed, req.clearance, stats)?;
            let mut start = 0;
            for (leg, &stop) in a.stops.iter().enumerate() {
                // Slides have constant orientation. For turning legs, use
                // the same angular intervals as moving-pair comparisons.
                let stride = if a.points[start].angle == a.points[stop].angle {
                    stop - start
                } else {
                    1
                };
                for k in (start..stop).step_by(stride) {
                    let poses = [a.points[k], a.points[k + stride]];
                    if let Some(hit) = stationary.first(poses, [Pose::START; 2], stats)? {
                        return Err(format!("{} leg {} blocked at {:?} and stationary {:?}, change the path or use route-motion",a.id,leg+1,hit.moving,hit.other));
                    }
                }
                start = stop;
            }
        }

        for (j, b) in paths.iter().enumerate().skip(i + 1) {
            let contact = Contact::new(boxes, a, Some(b), fixed, req.clearance, stats)?;
            for (name, left, right) in [
                ("start", Pose::START, Pose::START),
                (
                    "finish",
                    *a.points.last().unwrap(),
                    *b.points.last().unwrap(),
                ),
            ] {
                if let Some(hit) = contact.first([left; 2], [right; 2], stats)? {
                    return Err(format!(
                        "blocked {name} between {:?} and {:?}",
                        hit.moving, hit.other
                    ));
                }
            }
            pairs.push(Sweep {
                i,
                j,
                a: &a.points,
                b: &b.points,
                contact,
                cache: vec![0; 4 * a.points.len() * b.points.len()],
            });
        }
    }
    Ok(pairs)
}

impl Sweep<'_> {
    fn poses(&self, from: State, to: State) -> ([Pose; 2], [Pose; 2]) {
        (
            [self.a[from[self.i]], self.a[to[self.i]]],
            [self.b[from[self.j]], self.b[to[self.j]]],
        )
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
            let (a, b) = self.poses(from, to);
            let blocked = self.contact.first(a, b, stats)?.is_some();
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
            let (a, b) = self.poses(edge[0], edge[1]);
            if let Some(hit) = self.contact.first(a, b, stats)? {
                return Ok(Some(
                    json!({"a":hit.moving,"b":hit.other,"frame":frame as f64+hit.time}),
                ));
            }
        }
        Ok(None)
    }
}
