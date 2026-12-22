use super::{Fault, P};
use crate::model::caps::{intersects, turn};

fn near(p: P, a: P, b: P, gap: f64) -> bool {
    let [x, y] = [b[0] - a[0], b[1] - a[1]];
    let [u, v] = [p[0] - a[0], p[1] - a[1]];
    let t = ((x * u + y * v) / (x * x + y * y)).clamp(0., 1.);
    (u - t * x).hypot(v - t * y) <= gap
}

// Include the implicit closing edge along the axis for pole-to-pole solids.
// Each arc lies within the sagitta of its chord. Keep non-neighbouring
// segments separated by both chord errors even between sampled vertices.
pub(super) fn check(p: &[P], incoming: &[f64]) -> Result<f64, Fault> {
    let n = p.len();
    if n < 3 {
        return Err("a turned section needs at least three distinct points".into());
    }
    let mut area = 0.;
    for i in 0..n {
        let a = p[(i + n - 1) % n];
        let b = p[i];
        let c = p[(i + 1) % n];
        if a == b
            || (turn(a, b, c) == 0.
                && (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1]) < 0.)
        {
            return Err(format!("profile repeats or doubles back near point {i}").into());
        }
        area += turn(p[0], a, b);
        for j in i + 2..n {
            if i == 0 && j + 1 == n {
                continue;
            }
            let (c, d) = (p[j - 1], p[j]);
            if intersects(a, b, c, d) {
                return Err("profile must not cross or touch itself".into());
            }
            if !incoming.is_empty() {
                let gap = incoming[i] + incoming[j];
                if gap > 0.
                    && (near(a, c, d, gap)
                        || near(b, c, d, gap)
                        || near(c, a, b, gap)
                        || near(d, a, b, gap))
                {
                    return Err("fillets may intersect, reduce the radii or tolerance_mm".into());
                }
            }
        }
    }
    if area == 0. {
        return Err("profile has zero area".into());
    }
    Ok(area)
}
