//! Fit physical primitives after rectification. In perspective the centre of
//! the apparent ellipse need not be the projection of the bore centre.
use super::{Point, Result};

pub(crate) struct Opening {
    pub center: Point,
    pub size: Point,
    pub round: bool,
    pub samples: Vec<Point>,
}

fn mean(xs: impl Iterator<Item = f64> + Clone) -> f64 {
    xs.clone().sum::<f64>() / xs.count() as f64
}

fn circle(points: &[Point]) -> Option<(Point, Point)> {
    // Linear least squares on x² + y² = 2cx*x + 2cy*y + constant.
    let mx = mean(points.iter().map(|p| p[0]));
    let my = mean(points.iter().map(|p| p[1]));
    let (mut xx, mut xy, mut yy, mut xz, mut yz) = (0., 0., 0., 0., 0.);
    for &[u, v] in points {
        let (x, y) = (u - mx, v - my);
        let z = (x * x + y * y) / 2.;
        xx += x * x;
        xy += x * y;
        yy += y * y;
        xz += x * z;
        yz += y * z;
    }
    let det = xx * yy - xy * xy;
    if det <= 0. {
        return None;
    }
    let x = mx + (xz * yy - yz * xy) / det;
    let y = my + (yz * xx - xz * xy) / det;
    let radius = mean(points.iter().map(|p| (p[0] - x).hypot(p[1] - y)));
    Some(([x, y], [radius * 2.; 2]))
}

fn rectangle(points: &[Point]) -> Option<(Point, Point)> {
    let mut center = [0.; 2];
    let mut size = [0.; 2];
    for i in [0, 1] {
        let xs = points.iter().map(|p| p[i]);
        let lo = xs.clone().fold(f64::INFINITY, f64::min);
        let hi = xs.fold(f64::NEG_INFINITY, f64::max);
        center[i] = (hi + lo) / 2.;
        size[i] = hi - lo;
    }
    // Estimate each line away from the adjacent pair of sides.
    let mut result = [0.; 2];
    let mut extent = [0.; 2];
    for i in [0, 1] {
        let j = 1 - i;
        let [a, b] = [false, true].map(|positive| {
            mean(
                points
                    .iter()
                    .filter(|p| {
                        (p[i] > center[i]) == positive && (p[j] - center[j]).abs() < 0.35 * size[j]
                    })
                    .map(|p| p[i]),
            )
        });
        if !a.is_finite() || !b.is_finite() {
            return None;
        }
        result[i] = (a + b) / 2.;
        extent[i] = b - a;
    }
    Some((result, extent))
}

pub(super) fn fit(samples: Vec<Point>, pitch: f64, tolerance: f64) -> Result<Opening> {
    let mut choices = Vec::new();
    for (round, fit) in [(true, circle(&samples)), (false, rectangle(&samples))] {
        let Some((center, size)) = fit else { continue };
        if size.iter().any(|&s| s < 8. * pitch) {
            continue;
        }
        let mut worst = 0_f64;
        for p in &samples {
            let x = (p[0] - center[0]).abs();
            let y = (p[1] - center[1]).abs();
            let residual = if round {
                x.hypot(y) - size[0] / 2.
            } else {
                let (a, b) = (x - size[0] / 2., y - size[1] / 2.);
                a.max(0.).hypot(b.max(0.)) + a.max(b).min(0.)
            };
            worst = worst.max(residual.abs());
        }
        if worst <= tolerance.min(0.85 * pitch) {
            choices.push((center, size, round));
        }
    }
    if choices.len() != 1 {
        return Err("expected an unambiguous circle or aligned rectangle at least eight pixels across within tolerance".into());
    }
    let (center, size, round) = choices[0];
    Ok(Opening {
        center,
        size,
        round,
        samples,
    })
}
