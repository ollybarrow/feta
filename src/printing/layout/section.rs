//! Horizontal slice of an oriented, closed solid in printer millimetres.
use super::V;
use crate::model::math::{cross, dot, sub};

#[cfg(test)]
mod tests;

type Point = [f64; 2];

#[derive(Clone, Copy, Debug)]
pub(super) struct Section {
    pub area: f64,
    pub margin: f64,
}

fn turn(a: Point, b: Point, c: Point) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

// Andrew's monotone chain in counterclockwise order without a closing copy.
pub(super) fn hull(mut points: Vec<Point>) -> Vec<Point> {
    if !points.iter().flatten().all(|v| v.is_finite()) {
        return Vec::new();
    }
    points.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap());
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let mut hull = Vec::with_capacity(points.len() + 1);
    for _ in 0..2 {
        let start = hull.len();
        for &p in &points {
            while hull.len() >= start + 2 {
                let n = hull.len();
                if turn(hull[n - 2], hull[n - 1], p) > 0. {
                    break;
                }
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
        points.reverse();
    }
    hull
}

// Minimum signed distance to the supporting lines of the counterclockwise
// convex hull. The gravity line must be inside every supporting half-plane.
fn margin(points: Vec<Point>, center: Point) -> Option<f64> {
    let mut hull = hull(points);
    if hull.len() < 3 {
        return None;
    }
    hull.push(hull[0]);
    let mut gap = f64::INFINITY;
    for edge in hull.windows(2) {
        let (a, b) = (edge[0], edge[1]);
        let d = turn(a, b, center) / (b[0] - a[0]).hypot(b[1] - a[1]);
        if !d.is_finite() {
            return None;
        }
        gap = gap.min(d);
    }
    Some(gap)
}

// Always interpolate from the lower endpoint so adjacent triangles agree.
// At a vertex use the limit from below, including the top of an existing
// ledge but excluding a new ledge whose underside starts exactly here.
fn cut(low: V, high: V, z: f64) -> Point {
    if high[2] == z {
        return [high[0], high[1]];
    }
    let t = (z - low[2]) / (high[2] - low[2]);
    std::array::from_fn(|i| low[i] + t * (high[i] - low[i]))
}

pub(super) fn measure(points: &[V], indices: &[u32], z: f64) -> Option<Section> {
    let (faces, remainder) = indices.as_chunks::<3>();
    if !remainder.is_empty() || !z.is_finite() {
        return None;
    }
    let origin = *points.get(*indices.first()? as usize)?;
    let mut volume6 = 0.;
    let mut moment = [0.; 2];
    let mut area2 = 0.;
    let mut boundary = Vec::new();
    let mut level_edges = Vec::new();
    let height = z - origin[2];
    for &[i, j, k] in faces {
        // Accumulate signed tetrahedron volumes and first moments about a
        // point on the mesh to limit cancellation far from the bed origin.
        let a = sub(*points.get(i as usize)?, origin);
        let b = sub(*points.get(j as usize)?, origin);
        let c = sub(*points.get(k as usize)?, origin);
        let mass = dot(a, cross(b, c));
        volume6 += mass;
        for axis in 0..2 {
            moment[axis] += mass * (a[axis] + b[axis] + c[axis]);
        }
        if (a[2] < height) == (b[2] < height) && (b[2] < height) == (c[2] < height) {
            continue;
        }
        // The two crossings run from the descending edge to the ascending
        // edge. Signed area then subtracts holes and excludes gaps between feet.
        let mut start = [0.; 2];
        let mut end = [0.; 2];
        for (u, v) in [(a, b), (b, c), (c, a)] {
            if u[2] < height && v[2] >= height {
                end = cut(u, v, height);
            } else if v[2] < height && u[2] >= height {
                start = cut(v, u, height);
            }
        }
        if start == end {
            continue;
        }
        area2 += turn([0.; 2], start, end);
        if [a, b, c].iter().filter(|v| v[2] == height).count() == 2 {
            level_edges.push(if start < end {
                [start, end]
            } else {
                [end, start]
            });
        } else {
            boundary.extend([start, end]);
        }
    }
    if !volume6.is_finite() || volume6 <= 0. || !area2.is_finite() || area2 <= 0. {
        return None;
    }
    // A ridge tangent to the slice can contribute the same level edge in
    // opposite directions. Such zero-area lines must not enlarge the hull.
    level_edges.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap());
    for group in level_edges.chunk_by(|a, b| a == b) {
        if group.len() == 1 {
            boundary.extend(group[0]);
        }
    }
    let center = moment.map(|m| m / (4. * volume6));
    Some(Section {
        area: area2 / 2.,
        margin: margin(boundary, center)?,
    })
}
