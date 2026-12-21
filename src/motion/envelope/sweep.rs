//! Bound curved motion between rig samples, including driven and nested joints.
use super::{
    grid::{Grid, Pose, BUDGET},
    Bounds, Plan, Rig, V,
};
use crate::motion::{
    plan::Kind,
    rig::State,
    transform::{add, len, scale, spin, sub, unit, Frame, ID},
};

struct Joint<'a> {
    state: &'a State,
    axis: V,
    hinge: bool,
}

fn chain<'a>(plan: &Plan, rig: &'a Rig, mut i: usize) -> Result<Vec<Joint<'a>>, String> {
    let mut path = vec![];
    loop {
        let state = &rig.states[i];
        let joint = plan
            .joints
            .iter()
            .find(|j| j.id == state.track.name)
            .ok_or("unknown joint")?;
        path.push(Joint {
            state,
            axis: joint.axis.and_then(unit).ok_or("invalid joint axis")?,
            hinge: joint.kind == Kind::Hinge,
        });
        let Some(parent) = state.track.parent else {
            return Ok(path);
        };
        i = parent;
    }
}

fn pose(path: &[Joint], k: usize, f: f64) -> Frame {
    path.iter().rev().fold(Frame::REST, |base, j| {
        let s = j.state;
        let mut key = s.track.keys[k];
        let value = s.values[k] * (1. - f) + s.values[k + 1] * f;
        if j.hinge {
            key.rotation = spin(j.axis, value);
        } else {
            key.offset = scale(j.axis, value);
        }
        base.child(s.track.pivot, ID, key)
    })
}

// Parameter u runs from 0 to 1 on this baked interval. Carry a bounding
// sphere, speed V and acceleration A up the chain. In a rotating frame,
// |(Rx)''| <= A + 2 |ω| V + |ω|² r. A linear slide only adds speed.
fn bounds(path: &[Joint], k: usize, b: Bounds) -> (f64, f64) {
    let mut center = scale(add(b.lo, b.hi), 0.5);
    let mut r = len(scale(sub(b.hi, b.lo), 0.5));
    let (mut v, mut a) = (0., 0.);
    let mut size = b.magnitude();
    for j in path {
        let [x, y] = [j.state.values[k], j.state.values[k + 1]];
        let change = (x - y).abs();
        let pivot = j.state.track.pivot;
        size += 2. * len(pivot);
        if j.hinge {
            r += len(sub(center, pivot));
            center = pivot;
            let w = change.to_radians();
            a += w * (2. * v + w * r);
            v += w * r;
        } else {
            center = add(center, scale(j.axis, (x + y) * 0.5));
            r += change * 0.5;
            v += change;
            size += x.abs().max(y.abs());
        }
    }
    let guard = 64. * f64::from(f32::EPSILON) * size * (path.len() as f64);
    (a, guard.max(1e-9))
}

#[derive(Default)]
pub(super) struct Stats {
    pub guard: f64,
    pub deviation: f64,
    pub intervals: usize,
    work: usize,
}

impl Stats {
    pub fn sweep(
        &mut self,
        grid: &mut Grid,
        plan: &Plan,
        rig: &Rig,
        part: (usize, Bounds),
        margin: f64,
    ) -> Result<(), String> {
        let (owner, b) = part;
        let path = chain(plan, rig, owner)?;
        let mut start = Pose::at(rig.frame(Some(owner), 0), b);
        for k in 0..rig.times.len() - 1 {
            let (acc, guard) = bounds(&path, k, b);
            // A twice differentiable point deviates from its chord by
            // at most A h²/8. Limit that allowance to one eighth of a cell.
            let n = (acc / grid.cell).sqrt().ceil().max(1.);
            if n > 250_000. || !acc.is_finite() {
                return Err(BUDGET.into());
            }
            let error = acc / (8. * n * n);
            self.deviation = self.deviation.max(error);
            self.guard = self.guard.max(guard);
            let steps = n as usize;
            self.intervals += steps;
            self.work += steps * path.len();
            if self.intervals > 250_000 || self.work > 2_000_000 {
                return Err(BUDGET.into());
            }
            for j in 1..=steps {
                let frame = if j == steps {
                    rig.frame(Some(owner), k + 1)
                } else {
                    pose(&path, k, j as f64 / n)
                };
                let end = Pose::at(frame, b);
                grid.cover(&start, &end, margin + guard + error)?;
                start = end;
            }
        }
        Ok(())
    }
}
