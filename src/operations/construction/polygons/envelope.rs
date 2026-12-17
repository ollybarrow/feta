use super::*;

pub(super) fn hull(mut p: Vec<P>) -> Result<Vec<P>, Fault> {
    // Coordinates are finite. Treat +0 and -0 identically when sorting.
    p.sort_by(|a, b| a.partial_cmp(b).unwrap());
    p.dedup();
    // Andrew's monotone chain. The endpoint of each half starts the next.
    let mut out = Vec::new();
    for pass in 0..2 {
        let start = out.len();
        for &c in &p {
            while out.len() >= start + 2 {
                let a = out[out.len() - 2];
                let b = out[out.len() - 1];
                if cross(sub(b, a), sub(c, a)) > EPS * length(sub(b, a)) {
                    break;
                }
                out.pop();
            }
            out.push(c);
        }
        out.pop();
        if pass == 0 {
            p.reverse();
        }
    }
    if out.len() < 3 {
        return Err("need three distinct noncollinear points".into());
    }
    Ok(out)
}

pub(super) fn convex_hull(points: Vec<P>) -> Answer {
    Ok(json!({"vertices":hull(points)?}))
}

pub(super) fn bounding_rectangle(points: Vec<P>) -> Answer {
    let p = hull(points)?;
    let mut best = f64::INFINITY;
    let mut result = Value::Null;
    // At least one side of an optimum rectangle is flush with a hull edge.
    for (a, b) in edges(&p) {
        let u = unit(sub(b, a))?;
        let v = left(u);
        let (mut lo, mut hi, mut top) = (0.0_f64, 0.0_f64, 0.0_f64);
        for &point in &p {
            let d = sub(point, a);
            lo = lo.min(dot(d, u));
            hi = hi.max(dot(d, u));
            top = top.max(dot(d, v));
        }
        let area = (hi - lo) * top;
        if area < best {
            best = area;
            let l = add(a, scale(u, lo));
            let r = add(a, scale(u, hi));
            let h = scale(v, top);
            result = json!({"area":area,"width":hi-lo,"height":top,"angleDegrees":u[1].atan2(u[0]).to_degrees(),
                "vertices":[l,r,add(r,h),add(l,h)]});
        }
    }
    Ok(result)
}
