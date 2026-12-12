fn finite(v: f64, op: &str) -> Result<f64, String> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err(format!("non-finite result in {op}"))
    }
}

pub(super) fn evaluate(op: &str, args: &[f64]) -> Result<f64, String> {
    let value = match (op, args) {
        ("$add", [a, rest @ ..]) => rest.iter().try_fold(*a, |x, y| finite(x + y, op))?,
        ("$mul", [a, rest @ ..]) => rest.iter().try_fold(*a, |x, y| finite(x * y, op))?,
        ("$min", [a, rest @ ..]) => rest.iter().copied().fold(*a, f64::min),
        ("$max", [a, rest @ ..]) => rest.iter().copied().fold(*a, f64::max),
        ("$sub", [a, b]) => a - b,
        ("$div", [_, b]) if *b == 0. => return Err("division by zero".into()),
        ("$div", [a, b]) => a / b,
        ("$pow", [a, b]) => a.powf(*b),
        ("$hypot", [a, b]) => a.hypot(*b),
        ("$neg", [x]) => -x,
        ("$abs", [x]) => x.abs(),
        ("$sqrt", [x]) => x.sqrt(),
        ("$sin", [x]) => x.sin(),
        ("$cos", [x]) => x.cos(),
        ("$tan", [x]) => x.tan(),
        ("$atan2", [y, x]) => y.atan2(*x),
        ("$rad", [x]) => x.to_radians(),
        ("$deg", [x]) => x.to_degrees(),
        ("$clamp", [x, lo, hi]) if lo <= hi => x.clamp(*lo, *hi),
        _ => return Err(format!("unknown operator or invalid arguments for {op:?}")),
    };
    finite(value, op)
}
