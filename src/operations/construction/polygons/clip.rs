use super::*;

// Sutherland–Hodgman clipping. Empty, point and line results have zero area.
fn clip(p: &[P], origin: P, inward: P) -> Vec<P> {
    let mut out = vec![];
    let distance = |x| {
        let d = dot(sub(x, origin), inward);
        if d.abs() <= EPS {
            0.
        } else {
            d
        }
    };
    for (a, b) in edges(p) {
        let (x, y) = (distance(a), distance(b));
        if x >= 0. {
            out.push(a);
        }
        if x * y < 0. {
            out.push(add(a, scale(sub(b, a), x / (x - y))));
        }
    }
    if out.len() < 3 || twice_area(&out).abs() <= EPS * EPS {
        out.clear();
    }
    out
}

pub(super) fn clip_polygon(vertices: Vec<P>, a: P, b: P) -> Answer {
    validate(&vertices, true)?;
    let out = clip(&vertices, a, left(unit(sub(b, a))?));
    Ok(json!({"vertices":out,"area":0.5*twice_area(&out).abs()}))
}

pub(super) fn offset_polygon(vertices: Vec<P>, distance: f64) -> Answer {
    validate(&vertices, true)?;
    let p = hull(vertices)?;
    let mut out = vec![];
    if distance <= 0. {
        // An inset may remove entire edges, so intersect all moved half-planes.
        out = p.clone();
        for (a, b) in edges(&p) {
            let n = left(unit(sub(b, a))?);
            out = clip(&out, sub(a, scale(n, distance)), n);
            if out.is_empty() {
                break;
            }
        }
    } else {
        for (i, (a, b)) in edges(&p).enumerate() {
            let c = p[(i + 2) % p.len()];
            let (u, v) = (unit(sub(b, a))?, unit(sub(c, b))?);
            let denom = 1. + dot(u, v);
            if denom <= 1e-14 {
                return Err("corner too sharp for a stable miter".into());
            }
            out.push(sub(b, scale(left(add(u, v)), distance / denom)));
        }
    }
    Ok(json!({"vertices":out,"area":0.5*twice_area(&out).abs()}))
}
