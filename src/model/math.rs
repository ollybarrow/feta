pub(crate) type V = [f64; 3];
pub(crate) fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub(crate) fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(crate) fn scale(a: V, factor: f64) -> V {
    a.map(|x| x * factor)
}
pub(crate) fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(crate) fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub(crate) fn unit(a: V) -> Option<V> {
    let length = a[0].hypot(a[1]).hypot(a[2]);
    (length != 0.0 && length.is_finite()).then(|| a.map(|x| x / length))
}
pub(super) fn circle(n: usize) -> Vec<[f64; 2]> {
    (0..n)
        .map(|i| {
            let (s, c) = (std::f64::consts::TAU * i as f64 / n as f64).sin_cos();
            [c, s]
        })
        .collect()
}
pub(super) fn valid_coord(x: f64) -> bool {
    x.abs() <= 1e9
}
pub(super) fn valid_length(x: f64) -> bool {
    x > 0.0 && x <= 1e9
}
pub(super) fn check_segments(n: usize) -> Result<(), String> {
    if (3..=256).contains(&n) {
        Ok(())
    } else {
        Err("segments must be between 3 and 256".into())
    }
}

/// Account for subtraction roundoff on inclusive surface tolerances, such as
/// 501 mm - 500 mm. Zero tolerance gets no slack.
pub(crate) fn within_tolerance(a: V, b: V, distance: f64, tolerance: f64) -> bool {
    let magnitude = a
        .into_iter()
        .chain(b)
        .map(f64::abs)
        .fold(distance, f64::max);
    let slack = (8. * f64::EPSILON * magnitude).min(tolerance * 1e-9);
    distance <= tolerance + slack
}
