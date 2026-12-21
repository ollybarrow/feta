//! One translation space per permitted orientation. A second set of
//! forbidden offsets controls where adjacent orientations can connect.
use super::{
    arc,
    space::{Bounds, Wall},
    turn::Pose,
    Request, V,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Node {
    pub offset: V,
    pub layer: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Move {
    Slide(usize),
    Turn(usize),
}
impl Node {
    pub fn to(self, b: Self) -> Move {
        if self.layer == b.layer {
            Move::Slide(self.layer)
        } else {
            debug_assert_eq!(self.offset, b.offset);
            debug_assert_eq!(self.layer.abs_diff(b.layer), 1);
            Move::Turn(self.layer.min(b.layer))
        }
    }
}

pub(super) struct Layers<'a> {
    pub angles: Vec<f64>,
    pub slides: Vec<Vec<Wall<'a>>>,
    pub turns: Vec<Vec<Wall<'a>>>,
    pub limits: Bounds,
    pub radius: f64,
    pub max_guard: f64,
    pub pad: f64,
}

impl<'a> Layers<'a> {
    pub fn new(
        req: &Request,
        boxes: &BTreeMap<String, Bounds>,
        moving: &'a BTreeSet<String>,
        obstacles: &'a BTreeSet<String>,
        limits: Bounds,
    ) -> Result<Self, String> {
        let angles = req
            .turn
            .as_ref()
            .map_or_else(|| vec![0.], |t| t.angles.clone());
        let scale = req
            .waypoints
            .iter()
            .flatten()
            .map(|v| v.abs())
            .fold(req.clearance, f64::max);
        let margin = |s: f64| (16. * f64::from(f32::EPSILON) * s).max(1e-9);
        let pad = margin(scale);
        let mut result = Self {
            slides: vec![vec![]; angles.len()],
            turns: vec![vec![]; angles.len() - 1],
            limits,
            angles,
            pad,
            radius: 0.,
            max_guard: 0.,
        };
        for m in moving {
            let payload = *boxes.get(m).ok_or("missing payload geometry")?;
            let mut size = scale.max(payload.magnitude());
            let mut envelopes = vec![(Move::Slide(0), payload)];
            if let Some(t) = &req.turn {
                result.radius = result.radius.max(arc::radius(payload, t.pivot, t.axis));
                // Include cancellation at T(pivot) R T(-pivot) in the f32 guard.
                size = size.max(t.pivot.map(f64::abs).into_iter().fold(0., f64::max));
                envelopes.clear();
                for (i, &angle) in t.angles.iter().enumerate() {
                    let swept = |a, b| arc::swept(payload, t.pivot, t.axis, a, b);
                    envelopes.push((Move::Slide(i), swept(angle, angle)));
                    if i == 0 {
                        continue;
                    }
                    // Bound the entire arc in small intervals to avoid filling
                    // the empty interior of an off-centre part's circular path.
                    let a = t.angles[i - 1];
                    let count = ((angle - a) / 10.).ceil().max(1.) as u32;
                    let mut start = a;
                    for k in 1..=count {
                        let end = if k == count {
                            angle
                        } else {
                            a + (angle - a) * f64::from(k) / f64::from(count)
                        };
                        envelopes.push((Move::Turn(i - 1), swept(start, end)));
                        start = end;
                    }
                }
            }
            for o in obstacles {
                let fixed = *boxes.get(o).ok_or("missing obstacle geometry")?;
                // Keep roundoff local to the pair, even with distant scenery.
                let guard =
                    margin(size.max(fixed.magnitude())) * if req.turn.is_some() { 2. } else { 1. };
                result.max_guard = result.max_guard.max(guard);
                for &(kind, hull) in &envelopes {
                    let bounds = fixed.forbidden(hull, req.clearance + guard);
                    if (0..3).any(|i| bounds.hi[i] < limits.lo[i] || bounds.lo[i] > limits.hi[i]) {
                        continue;
                    }
                    let walls = match kind {
                        Move::Slide(i) => &mut result.slides[i],
                        Move::Turn(i) => &mut result.turns[i],
                    };
                    walls.push(Wall {
                        moving: m,
                        fixed: o,
                        bounds,
                    });
                }
            }
        }
        Ok(result)
    }

    pub fn walls(&self, kind: Move) -> &[Wall<'a>] {
        match kind {
            Move::Slide(i) => &self.slides[i],
            Move::Turn(i) => &self.turns[i],
        }
    }

    pub fn node(&self, offset: V, angle: f64) -> Node {
        Node {
            offset,
            layer: self.angles.partition_point(|a| *a < angle),
        }
    }

    pub fn pose(&self, p: Node) -> Pose {
        Pose {
            offset: p.offset,
            angle: self.angles[p.layer],
        }
    }

    pub fn turn_cost(&self, a: usize, b: usize) -> f64 {
        (self.angles[a] - self.angles[b]).abs().to_radians() * self.radius
    }
}
