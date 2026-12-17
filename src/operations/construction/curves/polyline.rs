use super::*;

pub(super) fn resample_polyline(p: Vec<V>, segments: usize) -> Answer {
    let mut lengths = vec![0.];
    let mut total = 0.;
    for pair in p.windows(2) {
        total += length(sub(pair[1], pair[0]));
        lengths.push(total);
    }
    if total <= EPS {
        return Err("polyline must have positive length".into());
    }
    let mut i = 0;
    let points = samples(segments, |t| {
        if t == 1. {
            return p[p.len() - 1];
        }
        let d = t * total;
        while lengths[i + 1] <= d {
            i += 1;
        }
        let fraction = (d - lengths[i]) / (lengths[i + 1] - lengths[i]);
        add(p[i], scale(sub(p[i + 1], p[i]), fraction))
    });
    Ok(json!({"points":points,"length":total,"spacing":total/segments as f64}))
}

pub(super) fn simplify_polyline(p: Vec<V>, tolerance: f64) -> Answer {
    let last = p.len() - 1;
    let mut stack = vec![(0, last)];
    let mut keep = vec![0, last];
    while let Some((a, b)) = stack.pop() {
        let v = sub(p[b], p[a]);
        let vv = dot(v, v);
        let mut max = tolerance;
        let mut split = None;
        for (i, &q) in p.iter().enumerate().take(b).skip(a + 1) {
            let u = sub(q, p[a]);
            let t = if vv == 0. {
                0.
            } else {
                (dot(u, v) / vv).clamp(0., 1.)
            };
            let d = length(sub(u, scale(v, t)));
            if d > max {
                max = d;
                split = Some(i);
            }
        }
        if let Some(i) = split {
            keep.push(i);
            stack.extend([(a, i), (i, b)]);
        }
    }
    keep.sort_unstable();
    let points: Vec<_> = keep.iter().map(|&i| p[i]).collect();
    Ok(json!({"points":points,"indices":keep}))
}
