//! Scalar constraints and their analytic derivatives share the same geometry primitives.
use super::{Point, Relation, Rule};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn delta(a: Point, b: Point) -> Point {
    [b[0] - a[0], b[1] - a[1]]
}

fn length([u, v]: Point) -> f64 {
    u.hypot(v)
}

fn direction(vector: Point) -> Result<Point, &'static str> {
    let n = length(vector);
    if !n.is_finite() || n <= 1e-12 {
        return Err("undefined direction, use distinct endpoints for each line");
    }
    Ok(vector.map(|x| x / n))
}

fn length_gradient(vector: Point) -> Result<Point, &'static str> {
    let n = length(vector);
    if !n.is_finite() {
        return Err("non-finite segment length");
    }
    // At a cusp there is no preferred direction. The solver can probe
    // nearby coordinates if the residual still needs to decrease.
    Ok(if n == 0. {
        [0.; 2]
    } else {
        vector.map(|v| v / n)
    })
}

fn angle_gradient(vector: Point) -> Result<Point, &'static str> {
    let [u, v] = direction(vector)?;
    let n = length(vector);
    Ok([-v / n, u / n])
}

fn cross(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

// A point to the left of directed line AB has positive offset.
fn offset(p: Point, a: Point, b: Point) -> Result<f64, &'static str> {
    Ok(cross(direction(delta(a, b))?, delta(a, p)))
}

// Unoriented line pairs repeat every half-turn. A signed angle instead
// distinguishes a vector from its reverse.
fn angle_error(ab: Point, cd: Point, target: f64, period: f64) -> Result<f64, &'static str> {
    let ab = direction(ab)?;
    let cd = direction(cd)?;
    let theta = cross(ab, cd).atan2(ab[0] * cd[0] + ab[1] * cd[1]);
    let error = theta - target;
    Ok(error - period * (error / period).round())
}

impl Rule {
    pub(super) fn evaluate(&self, x: &[f64], out: &mut Vec<f64>) -> Result<(), &'static str> {
        let [a, b, c, d] = self.offsets.map(|i| [x[i], x[i + 1]]);
        let start = out.len();
        match self.relation {
            Relation::Fix { at_mm } => out.extend(delta(at_mm, a)),
            Relation::Horizontal {} => out.push(b[1] - a[1]),
            Relation::Vertical {} => out.push(b[0] - a[0]),
            Relation::Coincident {} => out.extend(delta(a, b)),
            Relation::Distance { value_mm } => out.push(length(delta(a, b)) - value_mm),
            Relation::DeltaU { value_mm } => out.push(b[0] - a[0] - value_mm),
            Relation::DeltaV { value_mm } => out.push(b[1] - a[1] - value_mm),
            Relation::Midpoint {} => {
                out.extend([0, 1].map(|i| a[i] - (0.5 * b[i] + 0.5 * c[i])));
            }
            Relation::OnLine {} => out.push(offset(a, b, c)?),
            Relation::PointLineDistance { value_mm } => out.push(offset(a, b, c)? - value_mm),
            Relation::EqualLength {} => out.push(length(delta(a, b)) - length(delta(c, d))),
            Relation::Parallel {} => out.push(angle_error(delta(a, b), delta(c, d), 0., PI)?),
            Relation::Perpendicular {} => {
                out.push(angle_error(delta(a, b), delta(c, d), FRAC_PI_2, PI)?)
            }
            Relation::Angle { value_deg } => {
                let target = (value_deg % 360.).to_radians();
                out.push(angle_error(delta(a, b), delta(c, d), target, TAU)?);
            }
        }
        if out[start..].iter().any(|n| !n.is_finite()) {
            return Err("non-finite residual");
        }
        Ok(())
    }

    pub(super) fn jacobian(&self, x: &[f64], rows: &mut Vec<Vec<f64>>) -> Result<(), &'static str> {
        const U: Point = [1., 0.];
        const V: Point = [0., 1.];
        let [a, b, c, d] = self.offsets;
        let point = |i: usize| [x[i], x[i + 1]];
        let segment = |i, j| delta(point(i), point(j));
        let mut push = |terms: &[(usize, Point, f64)]| {
            let mut row = vec![0.; x.len()];
            // Accumulate both contributions when two segments share a vertex.
            for &(i, [u, v], factor) in terms {
                row[i] += u * factor;
                row[i + 1] += v * factor;
            }
            rows.push(row);
        };
        match self.relation {
            Relation::Fix { .. } => {
                for axis in [U, V] {
                    push(&[(a, axis, 1.)]);
                }
            }
            Relation::Coincident {} => {
                for axis in [U, V] {
                    push(&[(a, axis, -1.), (b, axis, 1.)]);
                }
            }
            Relation::Midpoint {} => {
                for axis in [U, V] {
                    push(&[(a, axis, 1.), (b, axis, -0.5), (c, axis, -0.5)]);
                }
            }
            Relation::Horizontal {} | Relation::DeltaV { .. } => push(&[(a, V, -1.), (b, V, 1.)]),
            Relation::Vertical {} | Relation::DeltaU { .. } => push(&[(a, U, -1.), (b, U, 1.)]),
            Relation::Distance { .. } => {
                let g = length_gradient(segment(a, b))?;
                push(&[(a, g, -1.), (b, g, 1.)]);
            }
            Relation::EqualLength {} => {
                let ab = length_gradient(segment(a, b))?;
                let cd = length_gradient(segment(c, d))?;
                push(&[(a, ab, -1.), (b, ab, 1.), (c, cd, 1.), (d, cd, -1.)]);
            }
            Relation::OnLine {} | Relation::PointLineDistance { .. } => {
                let bc = segment(b, c);
                let [u, v] = direction(bc)?;
                let normal = [-v, u];
                // Foot of the perpendicular from A is B + t(C - B).
                let [du, dv] = segment(b, a);
                let t = (u * du + v * dv) / length(bc);
                push(&[(a, normal, 1.), (b, normal, t - 1.), (c, normal, -t)]);
            }
            Relation::Parallel {} | Relation::Perpendicular {} | Relation::Angle { .. } => {
                // The residual is arg(CD) - arg(AB), up to a constant on
                // each branch of the wrap. The derivative is identical.
                let ab = angle_gradient(segment(a, b))?;
                let cd = angle_gradient(segment(c, d))?;
                push(&[(a, ab, 1.), (b, ab, -1.), (c, cd, -1.), (d, cd, 1.)]);
            }
        }
        Ok(())
    }
}
