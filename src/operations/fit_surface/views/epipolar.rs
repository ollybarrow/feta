//! Associate a partial dot image to the first, ordered survey. Never
//! manufacture pixels for hidden stations or guess between feasible matches.
use super::{Camera, Pixel, Result};
use crate::model::math::{cross, dot, sub, unit, V};
use std::f64::consts::TAU;

struct Plane {
    u: V,
    v: V,
}

impl Plane {
    fn new(a: &Camera, b: &Camera) -> Result<Self> {
        let axis = unit(sub(b.eye, a.eye)).ok_or("epipolar matching needs distinct eyes")?;
        let side = if axis[0].abs() < 0.9 {
            [1., 0., 0.]
        } else {
            [0., 1., 0.]
        };
        let u = unit(cross(axis, side)).ok_or("invalid baseline")?;
        Ok(Self {
            u,
            v: cross(axis, u),
        })
    }

    // Sight lines to the same point at positive depth project onto the
    // same oriented ray perpendicular to the baseline. A pixel error <= L
    // moves the unnormalised projection by at most L. Its disk of radius L
    // subtends a half-angle asin(L / distance). Allow error in BOTH images.
    fn bearing(&self, camera: &Camera, pixel: Pixel, limit: f64) -> Result<(f64, f64)> {
        let ray = camera.direction(pixel);
        let (x, y) = (dot(ray, self.u), dot(ray, self.v));
        let length = x.hypot(y);
        let radius = limit + 32. * f64::EPSILON * ray[0].hypot(ray[1]).hypot(ray[2]);
        if !length.is_finite() || length <= radius {
            return Err(
                "ambiguous bearing near the epipole, move a camera off the sight line".into(),
            );
        }
        Ok((y.atan2(x), (radius / length).asin()))
    }
}

pub(super) fn assign(
    anchor: &Camera,
    view: &Camera,
    dots: Vec<Pixel>,
    limit: f64,
) -> Result<Vec<Vec<Option<Pixel>>>> {
    let plane = Plane::new(anchor, view)?;
    let rows = anchor.points.len();
    let cols = anchor.points[0].len();
    let mut survey = Vec::with_capacity(3 * rows * cols);
    let mut widest = 0_f64;
    for (id, &pixel) in anchor.points.iter().flatten().enumerate() {
        let (angle, radius) =
            plane.bearing(anchor, pixel.ok_or("incomplete anchor grid")?, limit)?;
        widest = widest.max(radius);
        // Triplicate the sorted interval so queries spanning +/- pi need
        // no special case. Each search radius is strictly below pi.
        for offset in [-TAU, 0., TAU] {
            survey.push((angle + offset, radius, id));
        }
    }
    survey.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut candidates = Vec::with_capacity(dots.len());
    let mut edges = 0;
    for &pixel in &dots {
        let (angle, radius) = plane.bearing(view, pixel, limit)?;
        let tolerance = radius + 1e-12;
        let start = survey.partition_point(|t| t.0 < angle - tolerance - widest);
        let mut options = vec![];
        for &(a, r, id) in &survey[start..] {
            if a > angle + tolerance + widest {
                break;
            }
            if (angle - a).abs() <= tolerance + r {
                edges += 1;
                if edges > 262_144 {
                    return Err(
                        "too many candidate matches, change the baseline or supply ordered pixels"
                            .into(),
                    );
                }
                options.push(id);
            }
        }
        candidates.push(options);
    }
    let mut grid = vec![vec![None; cols]; rows];
    for (id, pixel) in unique(&candidates, rows * cols)?.into_iter().zip(dots) {
        grid[id / cols][id % cols] = Some(pixel);
    }
    Ok(grid)
}

// Match every visible dot once. Claim the only possible station of a dot
// and remove it from the other lists. If no forced dot remains, any full
// assignment could be changed along a cycle or a path to an unused station.
// Thus a unique solution is always found, including for a partial survey.
fn unique(options: &[Vec<usize>], stations: usize) -> Result<Vec<usize>> {
    let mut reverse = vec![vec![]; stations];
    let mut left = vec![];
    let mut stack = vec![];
    for (i, list) in options.iter().enumerate() {
        if list.is_empty() {
            return Err(format!("dot {i} has no compatible epipolar match").into());
        }
        if list.len() == 1 {
            stack.push(i)
        }
        left.push(list.len());
        for &station in list {
            reverse[station].push(i)
        }
    }
    let mut used = vec![false; stations];
    let mut assigned = vec![None; options.len()];
    while let Some(i) = stack.pop() {
        let &id = options[i]
            .iter()
            .find(|&&id| !used[id])
            .ok_or("conflicting epipolar matches")?;
        assigned[i] = Some(id);
        used[id] = true;
        for &j in &reverse[id] {
            if assigned[j].is_some() {
                continue;
            }
            left[j] -= 1;
            match left[j] {
                0 => {
                    return Err(
                        "conflicting epipolar matches, two dots require the same station".into(),
                    )
                }
                1 => stack.push(j),
                _ => {}
            }
        }
    }
    assigned
        .into_iter()
        .map(|id| {
            id.ok_or_else(|| {
                "ambiguous epipolar matches, use another camera baseline or ordered pixels".into()
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
