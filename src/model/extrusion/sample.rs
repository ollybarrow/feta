use super::{Contour, P};
use crate::model::math::{valid_coord, valid_length};
use std::f64::consts::FRAC_PI_2;

#[cfg(test)]
mod tests;

const LIMIT: usize = 4096;

pub(super) fn sample(shape: &Contour, tolerance: f64) -> Result<Vec<P>, String> {
    if !valid_length(tolerance) {
        return Err("chord tolerance must be positive and at most 1e9 m".into());
    }
    let ring = match *shape {
        Contour::Polygon { ref points } => {
            let mut ring = points.as_slice();
            if ring.len() > 1 && ring.first() == ring.last() {
                ring = &ring[..ring.len() - 1];
            }
            if ring.len() < 3 || points.len() > LIMIT {
                return Err(format!("polygon needs 3 to {LIMIT} points"));
            }
            ring.to_vec()
        }
        Contour::Circle { center, radius } => {
            if !valid_length(radius) {
                return Err("circle radius must be positive and at most 1e9 m".into());
            }
            rounded(center, [radius; 2], radius, 0., tolerance)?
        }
        Contour::Rectangle {
            center,
            size,
            radius,
        } => {
            if !size.into_iter().all(valid_length) {
                return Err("rectangle dimensions must be positive and at most 1e9 m".into());
            }
            rounded(center, size.map(|d| d / 2.), radius, 0., tolerance)?
        }
        Contour::Slot {
            center,
            length,
            width,
            angle_deg,
        } => {
            if !valid_length(length) || !valid_length(width) || length < width {
                return Err("slot requires 0 < width <= length <= 1e9 m".into());
            }
            rounded(
                center,
                [length / 2., width / 2.],
                width / 2.,
                angle_deg,
                tolerance,
            )?
        }
    };
    if !ring.iter().flatten().copied().all(valid_coord) {
        return Err("contour coordinates must be finite and within ±1e9 m".into());
    }
    if ring.windows(2).any(|w| w[0] == w[1]) || ring.first() == ring.last() {
        return Err("contour contains a zero-length edge".into());
    }
    Ok(ring)
}

// A chord spanning angle a has sagitta 2r sin²(a/4). Inverting this
// form avoids subtracting nearly equal numbers at tight tolerances.
fn quarter_steps(radius: f64, tolerance: f64) -> Result<usize, String> {
    let step = 4. * (tolerance / (2. * radius)).min(1.).sqrt().asin();
    let steps = (FRAC_PI_2 / step).ceil().max(3.) as usize;
    if steps > LIMIT / 4 {
        return Err(format!("chord tolerance requires more than {LIMIT} points"));
    }
    Ok(steps)
}

/// Peak radial error of the actual quarter-circle subdivision, in metres.
pub(super) fn sagitta(shape: &Contour, tolerance: f64) -> Result<f64, String> {
    let r = match shape {
        Contour::Polygon { .. } => 0.,
        Contour::Slot { width, .. } => *width * 0.5,
        Contour::Circle { radius, .. } | Contour::Rectangle { radius, .. } => *radius,
    };
    if r == 0. {
        return Ok(0.);
    }
    let n = quarter_steps(r, tolerance)? as f64;
    Ok(2. * r * (FRAC_PI_2 / (4. * n)).sin().powi(2))
}

fn rounded(
    center: P,
    half: P,
    radius: f64,
    angle_deg: f64,
    tolerance: f64,
) -> Result<Vec<P>, String> {
    if !center.into_iter().all(valid_coord) || !valid_coord(angle_deg) {
        return Err("contour center and angle must be finite and within ±1e9".into());
    }
    if !(0.0..=half[0].min(half[1])).contains(&radius) {
        return Err("corner radius must be nonnegative and at most half the shorter side".into());
    }
    let [x, y] = half.map(|v| v - radius);
    let mut ring = Vec::new();
    if radius == 0. {
        ring.extend([[x, y], [-x, y], [-x, -y], [x, -y]]);
    } else {
        let n = quarter_steps(radius, tolerance)?;
        if 4 * n + 2 * usize::from(x > 0.) + 2 * usize::from(y > 0.) > LIMIT {
            return Err(format!("chord tolerance requires more than {LIMIT} points"));
        }
        for (sx, sy) in [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)] {
            let forward = sx == sy;
            // Where two corner centers coincide, the next arc owns the tangent point.
            let straight = if forward { x } else { y };
            for i in 0..n + usize::from(straight > 0.) {
                let k = if forward { i } else { n - i };
                let [u, v] = if k == 0 {
                    [half[0], y]
                } else if k == n {
                    [x, half[1]]
                } else {
                    let (s, c) = (FRAC_PI_2 * k as f64 / n as f64).sin_cos();
                    [x + radius * c, y + radius * s]
                };
                ring.push([sx * u, sy * v]);
            }
        }
    }
    let (sin, cos) = match angle_deg.rem_euclid(360.) {
        0. => (0., 1.),
        90. => (1., 0.),
        180. => (0., -1.),
        270. => (-1., 0.),
        a => a.to_radians().sin_cos(),
    };
    for p in &mut ring {
        let [u, v] = *p;
        *p = [
            center[0] + (cos * u - sin * v),
            center[1] + (sin * u + cos * v),
        ];
    }
    Ok(ring)
}
