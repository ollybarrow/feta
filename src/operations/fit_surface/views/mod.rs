//! Intersect calibrated sight lines, then let the ordinary grid fitter
//! check the editable surface and its Packed representation.
mod camera;
mod schema;
pub(super) use schema::descriptor;

use super::Fault;
use crate::{
    model::math::{add, cross, dot, scale, sub, unit, V},
    operations::physics::linear::Matrix,
};
use camera::Camera;
use serde_json::{json, Value};

type Pixel = [f64; 2];
type Result<T> = std::result::Result<T, Fault>;

// Minimise the squared perpendicular distance to every ray. Each
// projector I - ddᵀ is symmetric and idempotent. Work relative to the
// first eye so a large common world translation cancels out.
fn intersect(views: &[Camera], row: usize, col: usize) -> Result<V> {
    let origin = views[0].eye;
    let mut system = Matrix::new(3);
    let mut rhs = [0.; 3];
    for view in views {
        let d = view.ray(view.points[row][col])?;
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
fn angle(views: &[Camera], point: V) -> Result<f64> {
    let mut best: f64 = 0.;
    let mut directions = Vec::new();
    for view in views {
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
    let views = input
        .into_iter()
        .map(Camera::read)
        .collect::<Result<Vec<_>>>()?;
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
    for (j, row) in grid.iter_mut().enumerate() {
        for (i, p) in row.iter_mut().enumerate() {
            *p = intersect(&views, j, i)?;
            for (k, view) in views.iter().enumerate() {
                let err = view.error(*p, view.points[j][i])?;
                if !err.is_finite() || err > limit {
                    return Err(format!("view {k} row {j} column {i}: reprojection error {err:.5} px exceeds {limit}").into());
                }
                if err > peak {
                    peak = err;
                    worst = [k, j, i];
                }
                sum += err * err;
            }
            let a = angle(&views, *p)?;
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
    Ok(
        json!({"views":views.len(),"points":rows*cols,"minAngleDeg":smallest,
        "maxReprojectionPx":peak,"rmsReprojectionPx":(sum / (rows*cols*views.len()) as f64).sqrt(),
        "worst":{"view":worst[0],"row":worst[1],"column":worst[2]}}),
    )
}

#[cfg(test)]
mod tests;
