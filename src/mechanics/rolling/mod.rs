//! Infer rolling assemblies from world-space geometry alone. Coincident rings
//! vote together but rotation needs a second, physically compatible wheel.
mod fit;
mod pca;
mod support;
#[cfg(test)]
mod tests;
mod trim;

use crate::model::{math::*, Mesh};
pub(crate) use pca::axes;

#[derive(Debug, Clone)]
pub struct Wheel {
    pub center: V,
    pub axis: V,
    pub radius: f64,
    pub width: f64,
    pub members: Vec<usize>,
    pub confidence: f64,
}

// Include radial braces lying in the rotating disc and tread segments.
// Reject small floating bolts, long central axles and stationary fork tubes.
fn carried(w: &Wheel, m: &Mesh) -> bool {
    let mut min = f64::INFINITY;
    let mut max = 0f64;
    let limit = (w.width * 0.62).max(0.08 * w.radius);
    let outer = (w.radius * 1.025).powi(2);
    for p in &m.positions {
        let d = sub(p.map(f64::from), w.center);
        let t = dot(w.axis, d);
        let r2 = dot(d, d) - t * t;
        if t.abs() > limit || r2 > outer {
            return false;
        }
        min = min.min(r2);
        max = max.max(r2);
    }
    min >= (0.8 * w.radius).powi(2)
        || (min < (0.45 * w.radius).powi(2) && max > (0.56 * w.radius).powi(2))
}

pub fn detect(meshes: &[Mesh]) -> Vec<Wheel> {
    let size = support::diagonal(meshes);
    if !size.is_finite() || size <= 0. {
        return vec![];
    }
    let candidates = fit::candidates(meshes, size * 0.012);
    let valid = support::accepted(meshes, &candidates);
    let mut wheels: Vec<_> = candidates
        .into_iter()
        .zip(valid)
        .filter_map(|(mut w, ok)| {
            w.confidence =
                (w.confidence - 0.20 + 0.05 * w.members.len().min(3) as f64).clamp(0., 1.);
            ok.then_some(w)
        })
        .collect();
    let mut used = vec![false; meshes.len()];
    for w in &wheels {
        for i in &w.members {
            used[*i] = true;
        }
    }
    for w in &mut wheels {
        trim::attach(w, meshes, &mut used);
    }
    for (i, m) in meshes.iter().enumerate() {
        if !used[i] && !m.positions.is_empty() {
            if let Some(w) = wheels.iter_mut().find(|w| carried(w, m)) {
                w.members.push(i);
            }
        }
    }
    let Some(first) = wheels.first().map(|w| w.axis) else {
        return wheels;
    };
    for w in &mut wheels {
        if dot(first, w.axis) < 0. {
            w.axis = scale(w.axis, -1.);
        }
        w.members.sort_unstable();
    }
    wheels
}
