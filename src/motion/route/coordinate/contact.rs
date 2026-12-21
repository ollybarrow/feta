//! Enclose both payloads over the same time interval. A point hit on
//! overlapping envelopes is a lower bound on the potential contact time.
use super::{arc, sweep::Stats, Bounds, Path, Pose, Turn, V};
use crate::motion::transform::sub;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
struct Interval {
    relative: V,
    angles: [f64; 2],
}

impl Interval {
    fn at(a: Pose, b: Pose) -> Self {
        Self {
            relative: sub(a.offset, b.offset),
            angles: [a.angle, b.angle],
        }
    }

    fn midpoint(self, other: Self) -> Self {
        Self {
            relative: std::array::from_fn(|i| (self.relative[i] + other.relative[i]) * 0.5),
            angles: std::array::from_fn(|i| (self.angles[i] + other.angles[i]) * 0.5),
        }
    }
}

pub(super) struct Hit<'a> {
    pub time: f64,
    pub moving: &'a str,
    pub other: &'a str,
}

struct Group {
    boxes: Vec<Bounds>,
    turn: Option<Turn>,
}

impl Group {
    fn envelope(&self, from: f64, to: f64) -> Vec<Bounds> {
        let Some(t) = self.turn else {
            return self.boxes.clone();
        };
        self.boxes
            .iter()
            .map(|b| arc::swept(*b, t.pivot, t.axis, from, to))
            .collect()
    }
}

struct Pair<'a> {
    names: [&'a str; 2],
    gap: f64,
    straight: Bounds,
}

pub(super) struct Contact<'a> {
    pairs: Vec<Pair<'a>>,
    groups: Option<[Group; 2]>,
}

impl<'a> Contact<'a> {
    pub fn new(
        boxes: &BTreeMap<String, Bounds>,
        a: &'a Path,
        b: Option<&'a Path>,
        fixed: &'a BTreeSet<String>,
        gap: f64,
        stats: &mut Stats,
    ) -> Result<Self, String> {
        let others = b.map_or(fixed, |p| &p.parts);
        stats.pairs += a.parts.len() * others.len();
        if stats.pairs > 32768 {
            return Err("coordinate at most 32768 selected part pairs".into());
        }
        let turns = [a.turn, b.and_then(|p| p.turn)];
        let rotating = turns.iter().any(Option::is_some);
        let scale = a.magnitude.max(b.map_or(0., |p| p.magnitude)).max(gap);
        let mut pairs = Vec::new();
        for m in &a.parts {
            let left = *boxes.get(m).ok_or("missing payload geometry")?;
            for o in others {
                let right = *boxes.get(o).ok_or("missing obstacle geometry")?;
                // Include both pivots and the translations in the allowance
                // for f32 composition, but keep large scenery local to its pair.
                let size = scale.max(left.magnitude()).max(right.magnitude());
                let factor = if rotating { 64. } else { 32. };
                let guard = (factor * f64::from(f32::EPSILON) * size).max(1e-9);
                stats.guard = stats.guard.max(guard);
                pairs.push(Pair {
                    names: [m, o],
                    gap: gap + guard,
                    straight: right.forbidden(left, gap + guard),
                });
            }
        }
        let groups = rotating.then(|| {
            std::array::from_fn(|i| Group {
                turn: turns[i],
                boxes: [&a.parts, others][i].iter().map(|p| boxes[p]).collect(),
            })
        });
        Ok(Self { pairs, groups })
    }

    pub fn first(
        &self,
        a: [Pose; 2],
        b: [Pose; 2],
        stats: &mut Stats,
    ) -> Result<Option<Hit<'a>>, String> {
        self.sweep(Interval::at(a[0], b[0]), Interval::at(a[1], b[1]), stats)
    }

    fn sweep(
        &self,
        start: Interval,
        end: Interval,
        stats: &mut Stats,
    ) -> Result<Option<Hit<'a>>, String> {
        stats.count(self.pairs.len())?;
        let envelopes = self.groups.as_ref().map(|g| {
            [
                g[0].envelope(start.angles[0], end.angles[0]),
                g[1].envelope(start.angles[1], end.angles[1]),
            ]
        });
        let earliest = self
            .pairs
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let wall = match &envelopes {
                    None => p.straight,
                    Some([a, b]) => b[i % b.len()].forbidden(a[i / b.len()], p.gap),
                };
                let time = wall.entry(start.relative, end.relative)?;
                Some(Hit {
                    time,
                    moving: p.names[0],
                    other: p.names[1],
                })
            })
            .min_by(|x, y| x.time.total_cmp(&y.time));

        // A whole-tick envelope can overlap when both parts traverse the
        // same space at different instants. Refine only possible contacts.
        if earliest.is_none() || (0..2).all(|i| (start.angles[i] - end.angles[i]).abs() <= 0.25) {
            return Ok(earliest);
        }
        let mid = start.midpoint(end);
        for (base, lo, hi) in [(0., start, mid), (0.5, mid, end)] {
            if let Some(mut hit) = self.sweep(lo, hi, stats)? {
                hit.time = base + 0.5 * hit.time;
                return Ok(Some(hit));
            }
        }
        Ok(None)
    }
}
