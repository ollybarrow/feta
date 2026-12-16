use super::*;

pub(super) const TOOLS: &[Construction] = &[
    geom!(circumcircle, "Construct the unique 2D circle through three noncollinear points.",
        "a":XY=>[0,0],"b":XY=>[4,0],"c":XY=>[0,3]),
    geom!(incircle, "Find the inscribed circle and side contact points of a 2D triangle.",
        "a":XY=>[0,0],"b":XY=>[4,0],"c":XY=>[0,3]),
    geom!(intersect_lines, "Intersect infinite 2D lines AB and CD. Report whether the intersection lies on each segment.",
        "a":XY=>[0,0],"b":XY=>[2,2],"c":XY=>[2,0],"d":XY=>[0,2]),
    geom!(intersect_circles, "Find all intersection points of two 2D circles or flag coincident circles.",
        "centerA":XY=>[0,0],"radiusA":LENGTH=>5,"centerB":XY=>[6,0],"radiusB":LENGTH=>5),
    geom!(intersect_line_circle, "Intersect an infinite 2D line AB with a circle. Order hits from A toward B.",
        "a":XY=>[0,0],"b":XY=>[1,0],"center":XY=>[0,1],"radius":LENGTH=>2),
    geom!(tangents_from_point, "Construct tangent lines from a 2D point to a circle, including the contact points.",
        "point":XY=>[5,0],"center":XY=>[0,0],"radius":LENGTH=>3),
    geom!(common_tangents, "Construct the external and internal common tangent lines of two 2D circles.",
        "centerA":XY=>[0,0],"radiusA":LENGTH=>3,"centerB":XY=>[8,0],"radiusB":LENGTH=>2),
    geom!(fillet_corner, "Round a 2D polyline corner. Return trimmed endpoints, arc center and signed sweep in degrees.",
        "start":XY=>[0,0],"corner":XY=>[10,0],"end":XY=>[10,5],"radius":LENGTH=>2),
];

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

fn triangle(a: P, b: P, c: P) -> Result<(P, P, f64), Fault> {
    let (u, v) = (sub(b, a), sub(c, a));
    let sine = cross(unit(u)?, unit(v)?);
    if sine.abs() <= EPS {
        return Err("triangle points must not be collinear".into());
    }
    Ok((u, v, cross(u, v)))
}

fn circumcircle(a: P, b: P, c: P) -> Answer {
    let (u, v, det) = triangle(a, b, c)?;
    let delta = scale(
        left(sub(scale(u, dot(v, v)), scale(v, dot(u, u)))),
        0.5 / det,
    );
    Ok(json!({"center":add(a,delta),"radius":length(delta)}))
}

fn incircle(a: P, b: P, c: P) -> Answer {
    let (u, v, det) = triangle(a, b, c)?;
    let perimeter = length(u) + length(v) + length(sub(c, b));
    let center = add(
        a,
        scale(
            add(scale(u, length(v)), scale(v, length(u))),
            1. / perimeter,
        ),
    );
    let foot = |p, q| {
        let d = sub(q, p);
        add(p, scale(d, dot(d, sub(center, p)) / dot(d, d)))
    };
    Ok(json!({"center":center,"radius":det.abs()/perimeter,
        "contacts":{"ab":foot(a,b),"bc":foot(b,c),"ca":foot(c,a)}}))
}

fn intersect_lines(a: P, b: P, c: P, d: P) -> Answer {
    let (u, v) = (unit(sub(b, a))?, unit(sub(d, c))?);
    let w = sub(c, a);
    let det = cross(u, v);
    if det.abs() <= EPS {
        let kind = if cross(w, u).abs() <= EPS {
            "coincident"
        } else {
            "parallel"
        };
        return Ok(json!({"kind":kind}));
    }
    let t = cross(w, v) / det;
    let s = cross(w, u) / det;
    Ok(json!({"kind":"point","point":add(a,scale(u,t)),
        "onAB":(-EPS..=length(sub(b,a))+EPS).contains(&t),
        "onCD":(-EPS..=length(sub(d,c))+EPS).contains(&s)}))
}

// Unit normals whose projection on a known baseline is h. The two
// solutions merge when the baseline is itself the contact normal.
fn normals(delta: P, h: f64) -> Vec<P> {
    let d = length(delta);
    if h.abs() > d + EPS {
        return vec![];
    }
    let e = scale(delta, 1. / d);
    let cos = (h / d).clamp(-1., 1.);
    if d - h.abs() <= EPS && h != 0. {
        return vec![scale(e, h.signum())];
    }
    let along = scale(e, cos);
    let across = scale(left(e), (1. - cos * cos).sqrt());
    vec![add(along, across), sub(along, across)]
}

fn intersect_circles(a: P, ra: f64, b: P, rb: f64) -> Answer {
    let delta = sub(b, a);
    let d = length(delta);
    if d <= EPS {
        let kind = if (ra - rb).abs() <= EPS {
            "coincident"
        } else {
            "disjoint"
        };
        return Ok(json!({"kind":kind,"points":[]}));
    }
    if d > ra + rb + EPS || d < (ra - rb).abs() - EPS {
        return Ok(json!({"kind":"disjoint","points":[]}));
    }
    let e = scale(delta, 1. / d);
    let x = (d + (ra - rb) * (ra + rb) / d) * 0.5;
    let base = add(a, scale(e, x));
    if (d - ra - rb).abs() <= EPS || (d - (ra - rb).abs()).abs() <= EPS {
        return Ok(json!({"kind":"tangent","points":[base]}));
    }
    let h = scale(left(e), ((ra - x) * (ra + x)).max(0.).sqrt());
    Ok(json!({"kind":"secant","points":[add(base,h),sub(base,h)]}))
}

fn intersect_line_circle(a: P, b: P, c: P, r: f64) -> Answer {
    let u = unit(sub(b, a))?;
    let d = cross(u, sub(c, a));
    if d.abs() > r + EPS {
        return Ok(json!({"points":[]}));
    }
    let base = sub(c, scale(left(u), d));
    if r - d.abs() <= EPS {
        return Ok(json!({"points":[base]}));
    }
    let h = scale(u, ((r - d) * (r + d)).sqrt());
    Ok(json!({"points":[sub(base,h),add(base,h)]}))
}

fn tangents_from_point(p: P, c: P, r: f64) -> Answer {
    let delta = sub(p, c);
    let lines: Vec<_> = normals(delta, r)
        .into_iter()
        .map(|n| json!({"contact":add(c,scale(n,r)),"direction":left(n)}))
        .collect();
    Ok(json!({"tangents":lines}))
}

fn common_tangents(a: P, ra: f64, b: P, rb: f64) -> Answer {
    let delta = sub(b, a);
    if length(delta) <= EPS {
        if (ra - rb).abs() <= EPS {
            return Err("coincident circles have infinitely many tangents".into());
        }
        return Ok(json!({"tangents":[]}));
    }
    let mut lines = Vec::new();
    for (kind, signed_r) in [("external", rb), ("internal", -rb)] {
        for n in normals(delta, ra - signed_r) {
            lines.push(json!({"kind":kind,"contactA":add(a,scale(n,ra)),
                "contactB":add(b,scale(n,signed_r)),"direction":left(n)}));
        }
    }
    Ok(json!({"tangents":lines}))
}

fn fillet_corner(start: P, corner: P, end: P, r: f64) -> Answer {
    let (a, b) = (sub(start, corner), sub(end, corner));
    let (u, v) = (unit(a)?, unit(b)?);
    let turn = cross(u, v);
    if turn.abs() <= EPS {
        return Err("fillet requires a noncollinear corner".into());
    }
    let angle = turn.abs().atan2(dot(u, v));
    let trim = r / (angle * 0.5).tan();
    if trim > length(a).min(length(b)) + EPS {
        return Err("radius exceeds available segment length".into());
    }
    let from = add(corner, scale(u, trim));
    let center = add(from, scale(left(u), turn.signum() * r));
    Ok(
        json!({"center":center,"radius":r,"start":from,"end":add(corner,scale(v,trim)),
        "trim":trim,"sweepDegrees":-turn.signum()*(180.-angle.to_degrees())}),
    )
}
