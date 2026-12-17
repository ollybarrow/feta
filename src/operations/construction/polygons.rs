mod clip;
mod envelope;

use super::{vector2::*, *};
use clip::{clip_polygon, offset_polygon};
use envelope::{bounding_rectangle, convex_hull, hull};

const OUTLINE: Points<2> = Points(3, MAX_POINTS);
pub(super) const TOOLS: &[Construction] = &[
    geom!(convex_hull, "Wrap 2D points in a counterclockwise convex hull, discarding collinear interior points.",
        "points":OUTLINE=>[[0,0],[4,0],[2,1],[4,3],[0,3]]),
    geom!(bounding_rectangle, "Find a minimum-area enclosing rectangle around 2D points, including orientation in degrees.",
        "points":OUTLINE=>[[0,0],[1,2],[3,1],[2,-1]]),
    geom!(polygon_properties, "Measure area, perimeter, winding and centroid of a simple 2D polygon. Omit the duplicate closing point.",
        "vertices":OUTLINE=>[[0,0],[6,0],[0,4]]),
    geom!(point_in_polygon, "Classify a point in a simple 2D polygon. Return the nearest boundary point and signed distance (negative inside).",
        "vertices":OUTLINE=>[[0,0],[5,0],[5,4],[0,4]],"point":XY=>[3,1]),
    geom!(clip_polygon, "Clip a convex 2D polygon to the closed half-plane left of the directed line AB.",
        "vertices":OUTLINE=>[[0,0],[5,0],[5,4],[0,4]],"a":XY=>[3,0],"b":XY=>[3,1]),
    geom!(offset_polygon, "Offset a convex 2D polygon with mitered corners. Positive distance expands and negative distance insets.",
        "vertices":OUTLINE=>[[0,0],[5,0],[5,4],[0,4]],"distance":SCALAR=>1),
    geom!(triangulate_polygon, "Triangulate a simple 2D polygon without holes. Return zero-based triangle indices into the supplied vertices.",
        "vertices":OUTLINE=>[[0,0],[5,0],[5,2],[1,2],[1,4],[0,4]]),
    geom!(fit_circle, "Fit a circle to measured 2D points using algebraic least squares. Return radial RMS and maximum residuals.",
        "points":OUTLINE=>[[5,0],[0,5],[-5,0],[0,-5],[3,4]]),
];

fn edges(p: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    p.iter().copied().zip(p.iter().copied().cycle().skip(1))
}

fn nearest(a: P, b: P, p: P) -> P {
    let d = sub(b, a);
    add(a, scale(d, (dot(d, sub(p, a)) / dot(d, d)).clamp(0., 1.)))
}

fn twice_area(p: &[P]) -> f64 {
    edges(p)
        .map(|(a, b)| cross(sub(a, p[0]), sub(b, p[0])))
        .sum()
}

fn validate(p: &[P], convex: bool) -> Result<f64, Fault> {
    let area = twice_area(p);
    let mut perimeter = 0.;
    for (i, (a, b)) in edges(p).enumerate() {
        let u = unit(sub(b, a))?;
        perimeter += length(sub(b, a));
        let v = unit(sub(p[(i + 2) % p.len()], b))?;
        let turn = cross(u, v);
        if turn.abs() <= EPS && dot(u, v) < 0. {
            return Err("polygon doubles back".into());
        }
        if convex && turn * area.signum() < -EPS {
            return Err("expected a convex polygon".into());
        }
        for (j, (c, d)) in edges(p).enumerate().skip(i + 2) {
            if i == 0 && j + 1 == p.len() {
                continue;
            }
            let e = sub(d, c);
            let crosses = cross(u, sub(c, a)) * cross(u, sub(d, a)) < 0.
                && cross(e, sub(a, c)) * cross(e, sub(b, c)) < 0.;
            let touches = |x, y, z| length(sub(nearest(x, y, z), z)) <= EPS;
            if crosses
                || touches(a, b, c)
                || touches(a, b, d)
                || touches(c, d, a)
                || touches(c, d, b)
            {
                return Err("polygon edges must not cross or touch".into());
            }
        }
    }
    if area.abs() <= EPS * perimeter {
        return Err("polygon has negligible area".into());
    }
    Ok(area)
}

fn polygon_properties(vertices: Vec<P>) -> Answer {
    let area = validate(&vertices, false)?;
    let o = vertices[0];
    let mut moment = [0.; 2];
    let mut perimeter = 0.;
    for (a, b) in edges(&vertices) {
        perimeter += length(sub(b, a));
        let (x, y) = (sub(a, o), sub(b, o));
        moment = add(moment, scale(add(x, y), cross(x, y)));
    }
    let winding = if area > 0. {
        "counterclockwise"
    } else {
        "clockwise"
    };
    Ok(
        json!({"area":0.5*area.abs(),"perimeter":perimeter,"winding":winding,
        "centroid":add(o,scale(moment,1./(3.*area)))}),
    )
}

fn point_in_polygon(vertices: Vec<P>, point: P) -> Answer {
    validate(&vertices, false)?;
    let mut inside = false;
    let mut best = f64::INFINITY;
    let mut boundary = vertices[0];
    for (a, b) in edges(&vertices) {
        let p = nearest(a, b, point);
        let d = length(sub(p, point));
        if d < best {
            best = d;
            boundary = p;
        }
        if (a[1] > point[1]) != (b[1] > point[1])
            && (cross(sub(b, a), sub(point, a)) > 0.) == (b[1] > a[1])
        {
            inside = !inside;
        }
    }
    let (kind, signed) = if best <= EPS {
        ("boundary", 0.)
    } else if inside {
        ("inside", -best)
    } else {
        ("outside", best)
    };
    Ok(json!({"kind":kind,"signedDistance":signed,"nearest":boundary}))
}

fn triangulate_polygon(vertices: Vec<P>) -> Answer {
    let area = validate(&vertices, false)?.abs();
    let flat: Vec<_> = vertices.iter().flatten().copied().collect();
    let indices = earcutr::earcut(&flat, &[], 2).map_err(|_| "triangulation failed")?;
    let (triangles, rest) = indices.as_chunks::<3>();
    let covered: f64 = triangles
        .iter()
        .map(|tri| twice_area(&tri.map(|i| vertices[i])).abs())
        .sum();
    if !rest.is_empty() || (covered - area).abs() > EPS * area {
        return Err("incomplete polygon triangulation".into());
    }
    Ok(json!({"triangles":triangles,"area":0.5*covered}))
}

fn fit_circle(mut points: Vec<P>) -> Answer {
    // Keep small features near the origin when summing coordinates.
    let reference = points[0];
    for p in &mut points {
        *p = sub(*p, reference);
    }
    let count = points.len() as f64;
    let origin = scale(points.iter().copied().fold([0.; 2], add), 1. / count);
    // Solve 2*q·offset + k = |q|² about the centroid to remove the k term.
    let (mut xx, mut xy, mut yy) = (0., 0., 0.);
    let mut rhs = [0.; 2];
    for &p in &points {
        let q = sub(p, origin);
        xx += q[0] * q[0];
        xy += q[0] * q[1];
        yy += q[1] * q[1];
        rhs = add(rhs, scale(q, 0.5 * dot(q, q)));
    }
    let det = xx * yy - xy * xy;
    if xx + yy <= count * EPS * EPS || det <= 1e-14 * (xx + yy).powi(2) {
        return Err("circle fit requires noncollinear points".into());
    }
    let offset = scale(
        [yy * rhs[0] - xy * rhs[1], xx * rhs[1] - xy * rhs[0]],
        1. / det,
    );
    let center = add(origin, offset);
    let radius = ((xx + yy) / count + dot(offset, offset)).sqrt();
    let mut sum = 0.;
    let mut max = 0.0_f64;
    for p in points {
        let error = (length(sub(p, center)) - radius).abs();
        max = max.max(error);
        sum += error * error;
    }
    Ok(
        json!({"center":add(reference,center),"radius":radius,"rmsError":(sum/count).sqrt(),"maxError":max}),
    )
}
