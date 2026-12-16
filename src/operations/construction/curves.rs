use super::{
    space::{length, unit},
    *,
};
use crate::model::math::{add, cross, dot, scale, sub, V};
use std::f64::consts::TAU;

pub(super) const TOOLS: &[Construction] = &[
    geom!(transform_frame, "Rigidly map 3D points from one frame into another. Each frame is [origin, point on +X, point toward +Y in XY].",
        "points":Points::<3>(1,MAX_POINTS)=>[[1,0,0],[0,1,0]],
        "source":Points::<3>(3,3)=>[[0,0,0],[1,0,0],[0,1,0]],
        "target":Points::<3>(3,3)=>[[2,0,0],[2,1,0],[1,0,0]]),
    geom!(rotate_about_axis, "Rotate 3D points about an axis through origin by a signed right-handed angle in degrees.",
        "points":Points::<3>(1,MAX_POINTS)=>[[2,0,0],[1,1,0]],
        "origin":XYZ=>[1,0,0],"axis":XYZ=>[0,0,1],"degrees":SCALAR=>90),
    geom!(sample_arc, "Construct a circular 3D arc from start through middle to end. Return center, sweep, exact length and samples.",
        "start":XYZ=>[1,0,0],"middle":XYZ=>[0,1,0],"end":XYZ=>[-1,0,0],"segments":Segments=>8),
    geom!(sample_bezier, "Evaluate a 3D Bézier curve at uniform parameter intervals with de Casteljau subdivision.",
        "control":Points::<3>(2,32)=>[[0,0,0],[2,4,0],[4,0,0]],"segments":Segments=>8),
    geom!(sample_spline, "Interpolate 3D waypoints with a uniform Catmull-Rom spline and linear endpoint tangents. Use at most 1023 segments total.",
        "points":Points::<3>(3,MAX_POINTS)=>[[0,0,0],[1,2,1],[3,1,0]],"segmentsPerSpan":Segments=>4),
    geom!(sample_helix, "Sample a cylindrical helix. The axis starts at origin and the projected radial direction sets zero angle. Use signed turns and total height.",
        "origin":XYZ=>[0,0,0],"axis":XYZ=>[0,0,1],"radial":XYZ=>[1,0,0],
        "radius":LENGTH=>4,"height":SCALAR=>12,"turns":SCALAR=>3,"segments":Segments=>48),
    geom!(resample_polyline, "Place samples at equal arc-length intervals on an open 3D polyline. Include both endpoints.",
        "points":Points::<3>(2,MAX_POINTS)=>[[0,0,0],[3,0,0],[3,5,0]],"segments":Segments=>4),
    geom!(simplify_polyline, "Simplify a 3D path with Douglas-Peucker using a maximum point-to-segment deviation. Return retained source indices.",
        "points":Points::<3>(2,MAX_POINTS)=>[[0,0,0],[1,0.02,0],[2,0,0],[2,2,0]],"tolerance":LENGTH=>0.05),
];

fn frame(points: &[V]) -> Result<[V; 3], Fault> {
    let x = unit(sub(points[1], points[0]))?;
    let z = unit(cross(x, unit(sub(points[2], points[0]))?))?;
    Ok([x, cross(z, x), z])
}

fn transform_frame(mut points: Vec<V>, source: Vec<V>, target: Vec<V>) -> Answer {
    let from = frame(&source)?;
    let to = frame(&target)?;
    for p in &mut points {
        let q = sub(*p, source[0]);
        *p = target[0];
        for (u, v) in from.into_iter().zip(to) {
            *p = add(*p, scale(v, dot(q, u)));
        }
    }
    Ok(json!({"points":points,"sourceAxes":from,"targetAxes":to}))
}

fn rotate_about_axis(mut points: Vec<V>, origin: V, axis: V, degrees: f64) -> Answer {
    let n = unit(axis)?;
    let (s, c) = degrees.to_radians().sin_cos();
    for p in &mut points {
        let q = sub(*p, origin);
        let rotated = add(scale(q, c), scale(cross(n, q), s));
        *p = add(origin, add(rotated, scale(n, dot(n, q) * (1. - c))));
    }
    Ok(json!({"points":points}))
}

fn samples(segments: usize, mut f: impl FnMut(f64) -> V) -> Vec<V> {
    (0..=segments)
        .map(|i| f(i as f64 / segments as f64))
        .collect()
}

fn sample_arc(a: V, b: V, c: V, segments: usize) -> Answer {
    let (u, v) = (sub(b, a), sub(c, a));
    let normal = unit(cross(unit(u)?, unit(v)?))?;
    let x = unit(u)?;
    let y = cross(normal, x);
    let dx = 0.5 * length(u);
    let dy = (0.5 * dot(v, v) - dx * dot(v, x)) / dot(v, y);
    let center = add(a, add(scale(x, dx), scale(y, dy)));
    let radial = sub(a, center);
    let tangent = cross(normal, radial);
    let end = sub(c, center);
    let sweep = dot(end, tangent).atan2(dot(end, radial)).rem_euclid(TAU);
    let radius = length(radial);
    let mut points = samples(segments, |t| {
        let (s, c) = (t * sweep).sin_cos();
        add(center, add(scale(radial, c), scale(tangent, s)))
    });
    points[0] = a;
    points[segments] = c;
    Ok(
        json!({"points":points,"normal":normal,"center":center,"radius":radius,
        "sweepDegrees":sweep.to_degrees(),"length":sweep*radius}),
    )
}

fn sample_bezier(control: Vec<V>, segments: usize) -> Answer {
    let mut row = control.clone();
    let points = samples(segments, |t| {
        row.copy_from_slice(&control);
        for end in (1..row.len()).rev() {
            for i in 0..end {
                row[i] = add(scale(row[i], 1. - t), scale(row[i + 1], t));
            }
        }
        row[0]
    });
    Ok(json!({"points":points}))
}

fn sample_spline(p: Vec<V>, per_span: usize) -> Answer {
    let count = (p.len() - 1) * per_span;
    if count >= MAX_POINTS {
        return Err("spline exceeds 1024 output points".into());
    }
    let mut out = Vec::with_capacity(count + 1);
    for i in 0..p.len() - 1 {
        let (a, b) = (p[i], p[i + 1]);
        let m = if i == 0 {
            sub(b, a)
        } else {
            scale(sub(b, p[i - 1]), 0.5)
        };
        let n = if i + 2 == p.len() {
            sub(b, a)
        } else {
            scale(sub(p[i + 2], a), 0.5)
        };
        for j in 0..per_span {
            let t = j as f64 / per_span as f64;
            let u = 1. - t;
            let pos = add(
                scale(a, u * u * (1. + 2. * t)),
                scale(b, t * t * (1. + 2. * u)),
            );
            out.push(add(pos, scale(sub(scale(m, u), scale(n, t)), t * u)));
        }
    }
    out.push(p[p.len() - 1]);
    Ok(json!({"points":out}))
}

fn sample_helix(
    origin: V,
    axis: V,
    radial: V,
    r: f64,
    height: f64,
    turns: f64,
    segments: usize,
) -> Answer {
    if turns == 0. {
        return Err("turns must be nonzero".into());
    }
    let n = unit(axis)?;
    let y = unit(cross(n, unit(radial)?))?;
    let x = cross(y, n);
    let points = samples(segments, |t| {
        let (s, c) = (t * TAU * turns).sin_cos();
        add(
            add(origin, scale(n, t * height)),
            add(scale(x, c * r), scale(y, s * r)),
        )
    });
    Ok(json!({"points":points,"length":height.hypot(TAU*r*turns)}))
}

fn resample_polyline(p: Vec<V>, segments: usize) -> Answer {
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

fn simplify_polyline(p: Vec<V>, tolerance: f64) -> Answer {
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
