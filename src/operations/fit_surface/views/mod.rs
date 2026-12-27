//! Intersect calibrated sight lines, then let the ordinary grid fitter
//! check the editable surface and its Packed representation.
mod camera;
mod epipolar;
mod schema;
pub(super) use schema::descriptor;

use super::Fault;
use crate::{
    model::math::{add, cross, dot, scale, sub, unit, V},
    operations::physics::linear::Matrix,
};
use camera::Camera;
use serde_json::{json, Value};

type Observation<'a> = (usize, &'a Camera, Pixel);
type Pixel = [f64; 2];
type Result<T> = std::result::Result<T, Fault>;

// Minimise the squared perpendicular distance to every ray. Each
// projector I - ddᵀ is symmetric and idempotent. Work relative to the
// first eye so a large common world translation cancels out.
fn intersect(views: &[Observation]) -> Result<V> {
    let origin = views[0].1.eye;
    let mut system = Matrix::new(3);
    let mut rhs = [0.; 3];
    for &(_, view, pixel) in views {
        let d = view.ray(pixel)?;
        let offset = sub(view.eye, origin);
        for i in 0..3 {
            system.add(1., &[(i, 1.)]);
        }
        system.add(-1., &[(0, d[0]), (1, d[1]), (2, d[2])]);
        rhs = add(rhs, sub(offset, scale(d, dot(offset, d))));
    }
    let x = system
        .solve(&rhs, &[None; 3])
        .map_err(|_| "degenerate rays, increase camera separation")?;
    Ok(add(origin, [x[0], x[1], x[2]]))
}

// At least one pair must constrain depth. Nearly opposing sight lines
// are just as ill-conditioned as nearly parallel ones.
fn angle(views: &[Observation], point: V) -> Result<f64> {
    let mut best: f64 = 0.;
    let mut directions = Vec::new();
    for &(_, view, _) in views {
        let d = unit(sub(point, view.eye)).ok_or("point at camera centre")?;
        for &other in &directions {
            let n = cross(d, other);
            best = best.max(dot(n, n).sqrt().atan2(dot(d, other).abs()));
        }
        directions.push(d);
    }
    Ok(best.to_degrees())
}

pub(super) fn reconstruct(args: &mut Value) -> Result<Value> {
    let fields = args.as_object_mut().ok_or("expected fitting arguments")?;
    let limit = fields
        .remove("maxReprojectionPx")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.75);
    let minimum = fields
        .remove("minAngleDeg")
        .and_then(|v| v.as_f64())
        .unwrap_or(5.);
    if !(1.0..=90.).contains(&minimum) || !(0.0..=10.).contains(&limit) {
        return Err("expected minAngleDeg 1..90 and maxReprojectionPx 0..10".into());
    }
    let Some(Value::Array(input)) = fields.remove("views") else {
        return Err("expected calibrated views".into());
    };
    if !(2..=8).contains(&input.len()) {
        return Err("expected 2..8 calibrated views".into());
    }
    let mut views = Vec::with_capacity(input.len());
    for value in input {
        let view = Camera::read(value, views.first(), limit)?;
        views.push(view);
    }
    let rows = views[0].points.len();
    let cols = views[0].points[0].len();
    if views
        .iter()
        .any(|v| v.points.len() != rows || v.points[0].len() != cols)
    {
        return Err("all views must use the same grid dimensions".into());
    }
    let mut grid = vec![vec![[0.; 3]; cols]; rows];
    let mut smallest: f64 = 90.;
    let mut peak = 0.;
    let mut worst = [0; 3];
    let mut sum = 0.;
    let mut counts = vec![0; views.len()];
    let mut fewest = views.len();
    let mut seen = Vec::with_capacity(views.len());
    for (j, row) in grid.iter_mut().enumerate() {
        for (i, p) in row.iter_mut().enumerate() {
            seen.clear();
            for (k, view) in views.iter().enumerate() {
                if let Some(pixel) = view.points[j][i] {
                    seen.push((k, view, pixel));
                    counts[k] += 1usize;
                }
            }
            if seen.len() < 2 {
                return Err(format!("insufficient camera coverage at row {j} column {i}").into());
            }
            fewest = fewest.min(seen.len());
            *p = intersect(&seen)?;
            for &(k, view, pixel) in &seen {
                let err = view.error(*p, pixel)?;
                if !err.is_finite() || err > limit {
                    return Err(format!("view {k} row {j} column {i}: reprojection error {err:.5} px exceeds {limit}").into());
                }
                if err > peak {
                    peak = err;
                    worst = [k, j, i];
                }
                sum += err * err;
            }
            let a = angle(&seen, *p)?;
            if a < minimum {
                return Err(format!(
                    "row {j} column {i}: triangulation angle {a:.5}° below {minimum}°"
                )
                .into());
            }
            smallest = smallest.min(a);
        }
    }
    fields.insert("grid".into(), serde_json::to_value(grid)?);
    let observations: usize = counts.iter().sum();
    let mut result = json!({"views":views.len(),"points":rows*cols,"minAngleDeg":smallest,
        "maxReprojectionPx":peak,"rmsReprojectionPx":(sum / observations as f64).sqrt(),
        "worst":{"view":worst[0],"row":worst[1],"column":worst[2]}});
    if views.iter().any(|v| v.matched) {
        result["correspondence"] = json!({"observations":observations,"matchedPerView":counts,
            "minViewsPerPoint":fewest});
    }
    Ok(result)
}

#[cfg(test)]
mod partial_tests;
#[cfg(test)]
mod tests;
