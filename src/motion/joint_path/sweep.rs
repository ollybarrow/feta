//! Bounds on vertex motion from the midpoint of a linear joint-space edge.
use super::space::Space;
use crate::{
    collision::{bvh::Bounds, Collider, Posed},
    motion::transform::{len, sub, Frame, V},
};
use std::{array::from_fn, cell::OnceCell};

pub(super) struct Body {
    pub name: String,
    pub owner: Option<usize>,
    pub mesh: Collider,
    pub rest: Bounds,
}

pub(super) struct Sample<'a> {
    body: &'a Body,
    frame: Frame,
    bounds: Bounds,
    mesh: OnceCell<Posed<'a>>,
}

impl Body {
    pub fn at(&self, frames: &[Frame]) -> Sample<'_> {
        let frame = self.owner.map_or(Frame::REST, |j| frames[j]);
        let bounds = Bounds::of((0..8).map(|mask| {
            frame.point(from_fn(|i| {
                if mask & (1 << i) == 0 {
                    self.rest.low[i]
                } else {
                    self.rest.high[i]
                }
            }))
        }));
        Sample {
            body: self,
            frame,
            bounds,
            mesh: OnceCell::new(),
        }
    }
}

#[derive(Default)]
pub(super) struct Travel {
    pub distance: f64,
    axis: V,
}

impl Sample<'_> {
    pub fn mesh(&self) -> &Posed<'_> {
        self.mesh
            .get_or_init(|| self.body.mesh.posed(|p| self.frame.point(p)))
    }

    /// Walk outward from the midpoint, changing descendants first. Each
    /// parent still has its midpoint frame when we apply a child's move.
    /// A common ancestor moves both objects rigidly, so omit it on both sides.
    pub fn include(
        &self,
        space: &Space,
        frames: &[Frame],
        a: &[f64],
        b: &[f64],
        common: Option<usize>,
        travel: &mut Travel,
    ) {
        let mut joint = self.body.owner;
        let mut prev = None;
        let mut radius = 0.;
        while joint != common {
            let i = joint.unwrap();
            let j = &space.axes[i];
            let base = j.parent.map_or(Frame::REST, |k| frames[k]);
            let axis = base.vector(j.direction);
            joint = j.parent;
            let half = (a[i] - b[i]).abs() * 0.5;
            if j.hinge {
                // Radius about the next pivot grows by at most the distance
                // between pivots plus the strokes of intervening slides.
                radius += if let Some(p) = prev {
                    len(sub(j.pivot, p))
                } else {
                    let r = &self.body.rest;
                    len(from_fn(|k| {
                        (r.low[k] - j.pivot[k])
                            .abs()
                            .max((r.high[k] - j.pivot[k]).abs())
                    }))
                };
                prev = Some(j.pivot);
                let arc = radius * half.to_radians().min(2.);
                travel.distance += arc;
                for k in 0..3 {
                    // Motion about this axis lies in its perpendicular plane.
                    travel.axis[k] += arc * axis[(k + 1) % 3].hypot(axis[(k + 2) % 3]);
                }
            } else {
                radius += a[i].abs().max(b[i].abs());
                travel.distance += half;
                for (t, x) in travel.axis.iter_mut().zip(axis) {
                    *t += half * x.abs();
                }
            }
        }
    }

    pub fn separate(&self, other: &Self, travel: &Travel, min: f64) -> bool {
        let mut bound = self.bounds;
        for i in 0..3 {
            bound.low[i] -= travel.axis[i];
            bound.high[i] += travel.axis[i];
        }
        let guard = 64. * f64::EPSILON * bound.magnitude().max(other.bounds.magnitude());
        bound.gap2(&other.bounds) > (min + guard).powi(2)
    }
}
