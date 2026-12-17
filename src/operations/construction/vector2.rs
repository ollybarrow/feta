use super::{Fault, EPS};

pub(super) type P = [f64; 2];
pub(super) fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}
pub(super) fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
pub(super) fn scale(a: P, s: f64) -> P {
    [a[0] * s, a[1] * s]
}
pub(super) fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
pub(super) fn left(a: P) -> P {
    [-a[1], a[0]]
}
pub(super) fn cross(a: P, b: P) -> f64 {
    dot(left(a), b)
}
pub(super) fn length(a: P) -> f64 {
    dot(a, a).sqrt()
}
pub(super) fn unit(a: P) -> Result<P, Fault> {
    let n = length(a);
    if n <= EPS {
        return Err("expected a nonzero 2D direction".into());
    }
    Ok(scale(a, 1. / n))
}
