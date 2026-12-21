use super::patch::{length, Patch, Patches};
use crate::model::math::{sub, valid_coord};

const LIMIT: usize = 250_000;
const TOO_DENSE: &str =
    "spline_surface needs over 250000 vertices; increase tolerance or split the grid";

#[derive(Default)]
struct Bounds {
    uu: f64,
    vv: f64,
    uv: f64,
    round: f64,
}

// Bernstein basis weights form a convex partition of unity. Bound each
// derivative by its largest control vector. The linear interpolation
// remainder in each axis is M*h²/8. The difference between the bilinear
// interpolant and a diagonal triangle is at most a quarter of the mixed
// corner difference (the integral of the mixed partial over the cell).
fn bounds(p: &Patch) -> Result<Bounds, String> {
    let mut b = Bounds::default();
    for j in 0..4 {
        for i in 0..4 {
            let q = p[j][i];
            if !q.into_iter().all(valid_coord) {
                return Err("spline_surface control outside coordinate bounds".into());
            }
            b.round = b.round.max(length(q) * 2f64.powi(-24) + 2e-45);
            if i >= 2 {
                let s = sub(sub(q, p[j][i - 1]), sub(p[j][i - 1], p[j][i - 2]));
                b.uu = b.uu.max(0.75 * length(s));
            }
            if j >= 2 {
                let s = sub(sub(q, p[j - 1][i]), sub(p[j - 1][i], p[j - 2][i]));
                b.vv = b.vv.max(0.75 * length(s));
            }
            if i >= 1 && j >= 1 {
                let s = sub(sub(q, p[j][i - 1]), sub(p[j - 1][i], p[j - 1][i - 1]));
                b.uv = b.uv.max(2.25 * length(s));
            }
        }
    }
    Ok(b)
}

pub(super) struct Layout {
    pub u: Vec<usize>,
    pub v: Vec<usize>,
    pub bound: f64,
}

impl Layout {
    pub fn new(patches: &Patches, tolerance: f64) -> Result<Self, String> {
        let mut u = vec![1usize; patches[0].len()];
        let mut v = vec![1usize; patches.len()];
        let mut bound: f64 = 0.;
        for (j, row) in patches.iter().enumerate() {
            for (i, p) in row.iter().enumerate() {
                let b = bounds(p)?;
                if b.round > tolerance {
                    return Err("spline_surface tolerance below float32 precision; move closer to origin or increase tolerance".into());
                }
                // One count per strip keeps neighbouring patch edges identical.
                loop {
                    let (x, y) = (u[i] as f64, v[j] as f64);
                    let (a, c) = (b.uu / (x * x), b.vv / (y * y));
                    let twist = b.uv / (x * y);
                    let error = a + c + twist + b.round;
                    if error <= tolerance {
                        bound = bound.max(error);
                        break;
                    }
                    // A mixed term shrinks equally along either axis. Keep the
                    // grid balanced when it dominates tiny pure-derivative noise.
                    let split_u = if twist >= a.max(c) || a == c {
                        x <= y
                    } else {
                        a > c
                    };
                    if split_u {
                        u[i] *= 2;
                    } else {
                        v[j] *= 2;
                    }
                    if u[i] > LIMIT || v[j] > LIMIT {
                        return Err(TOO_DENSE.into());
                    }
                }
            }
        }
        if 1 + u.iter().sum::<usize>() > LIMIT / (1 + v.iter().sum::<usize>()) {
            return Err(TOO_DENSE.into());
        }
        Ok(Self { u, v, bound })
    }
}

pub(super) fn samples(counts: &[usize], axis: &[f64]) -> Vec<(usize, f64, f32)> {
    let mut out = Vec::new();
    for (i, &n) in counts.iter().enumerate() {
        for k in 0..n {
            let t = k as f64 / n as f64;
            let uv = axis[i] + (axis[i + 1] - axis[i]) * t;
            out.push((i, t, uv as f32));
        }
    }
    out.push((counts.len() - 1, 1., 1.));
    out
}
