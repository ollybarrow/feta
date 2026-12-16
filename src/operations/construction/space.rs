use super::*;
use crate::model::math::{add, cross, dot, scale, sub, V};

pub(super) const TOOLS: &[Construction] = &[
    geom!(fit_plane, "Fit a 3D plane by orthogonal least squares. Report centroid, unit normal, RMS and maximum point-to-plane error.",
        "points":Points::<3>(3,MAX_POINTS)=>[[0,0,0],[2,0,2],[0,2,0],[2,2,2]]),
    geom!(intersect_planes, "Intersect two 3D planes defined by origins and normals. Return a point and unit direction for a line intersection.",
        "originA":XYZ=>[1,0,0],"normalA":XYZ=>[1,0,0],
        "originB":XYZ=>[0,2,0],"normalB":XYZ=>[0,1,0]),
    geom!(intersect_three_planes, "Solve for a unique corner shared by three 3D planes, each specified by an origin and a normal.",
        "originA":XYZ=>[1,0,0],"normalA":XYZ=>[1,0,0],
        "originB":XYZ=>[0,2,0],"normalB":XYZ=>[0,1,0],
        "originC":XYZ=>[0,0,3],"normalC":XYZ=>[0,0,1]),
    geom!(intersect_line_plane, "Intersect infinite 3D line AB with a plane. Report signed travel from A toward B and inclusion in segment AB.",
        "a":XYZ=>[0,0,2],"b":XYZ=>[0,0,-1],"origin":XYZ=>[0,0,0],"normal":XYZ=>[0,0,1]),
    geom!(closest_lines, "Find the shortest connector between infinite 3D lines AB and CD, including skew and parallel cases.",
        "a":XYZ=>[0,0,0],"b":XYZ=>[1,0,0],"c":XYZ=>[2,0,1],"d":XYZ=>[2,1,1]),
    geom!(project_to_plane, "Orthogonally project 3D points onto a plane and return signed distances along its normal.",
        "points":Points::<3>(1,MAX_POINTS)=>[[1,2,3],[3,2,1]],"origin":XYZ=>[0,0,2],"normal":XYZ=>[0,0,1]),
    geom!(intersect_plane_sphere, "Section a sphere with a plane and return the resulting circle, tangent point or empty section.",
        "center":XYZ=>[0,0,0],"radius":LENGTH=>5,"origin":XYZ=>[0,0,3],"normal":XYZ=>[0,0,1]),
    geom!(trilaterate, "Locate all 3D points at the given distances from three noncollinear anchors using sphere intersection.",
        "a":XYZ=>[0,0,0],"distanceA":LENGTH=>5,
        "b":XYZ=>[6,0,0],"distanceB":LENGTH=>5,
        "c":XYZ=>[0,6,0],"distanceC":LENGTH=>5),
];

pub(super) fn length(v: V) -> f64 {
    dot(v, v).sqrt()
}
pub(super) fn unit(v: V) -> Result<V, Fault> {
    let n = length(v);
    if n <= EPS {
        return Err("expected a nonzero 3D direction".into());
    }
    Ok(scale(v, 1. / n))
}

// Symmetric Jacobi rotations diagonalize the covariance and accumulate the
// principal axes as columns. The least-variance axis is the plane normal.
fn least_axis(mut m: [V; 3]) -> Result<V, Fault> {
    let mut axes = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let trace = m[0][0] + m[1][1] + m[2][2];
    for _ in 0..12 {
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            if m[i][j].abs() <= 1e-15 * trace {
                continue;
            }
            let (s, c) = (0.5 * (2. * m[i][j]).atan2(m[j][j] - m[i][i])).sin_cos();
            let rotate = |a: f64, b: f64| (c * a - s * b, s * a + c * b);
            for row in m.iter_mut().chain(axes.iter_mut()) {
                (row[i], row[j]) = rotate(row[i], row[j]);
            }
            for k in 0..3 {
                (m[i][k], m[j][k]) = rotate(m[i][k], m[j][k]);
            }
        }
    }
    let mut indices = [0, 1, 2];
    indices.sort_by(|&i, &j| m[i][i].total_cmp(&m[j][j]));
    let [i, j, _] = indices;
    if m[j][j] - m[i][i] <= 1e-14 * trace {
        return Err("points do not define a unique stable plane".into());
    }
    let n = axes.map(|row| row[i]);
    let dominant = n
        .into_iter()
        .max_by(|x, y| x.abs().total_cmp(&y.abs()))
        .unwrap();
    Ok(scale(n, dominant.signum()))
}

fn fit_plane(mut points: Vec<V>) -> Answer {
    let reference = points[0];
    for p in &mut points {
        *p = sub(*p, reference);
    }
    let count = points.len() as f64;
    let origin = scale(points.iter().copied().fold([0.; 3], add), 1. / count);
    let mut matrix = [[0.; 3]; 3];
    for &p in &points {
        let q = sub(p, origin);
        for (row, weight) in matrix.iter_mut().zip(q) {
            *row = add(*row, scale(q, weight));
        }
    }
    if matrix[0][0] + matrix[1][1] + matrix[2][2] <= count * EPS * EPS {
        return Err("plane fit points are too close together".into());
    }
    let n = least_axis(matrix)?;
    let mut sum = 0.;
    let mut max = 0.0_f64;
    for p in points {
        let error = dot(sub(p, origin), n).abs();
        max = max.max(error);
        sum += error * error;
    }
    Ok(
        json!({"origin":add(reference,origin),"normal":n,"rmsError":(sum/count).sqrt(),"maxError":max}),
    )
}

fn intersect_planes(a: V, na: V, b: V, nb: V) -> Answer {
    let (u, v) = (unit(na)?, unit(nb)?);
    let d = cross(u, v);
    let h = dot(sub(b, a), v);
    if length(d) <= EPS {
        let kind = if h.abs() <= EPS {
            "coincident"
        } else {
            "parallel"
        };
        return Ok(json!({"kind":kind}));
    }
    let p = add(a, scale(cross(d, u), h / dot(d, d)));
    Ok(json!({"kind":"line","point":p,"direction":unit(d)?}))
}

fn intersect_three_planes(a: V, na: V, b: V, nb: V, c: V, nc: V) -> Answer {
    let (u, v, w) = (unit(na)?, unit(nb)?, unit(nc)?);
    let det = dot(u, cross(v, w));
    if det.abs() <= EPS {
        return Err("planes do not determine a unique stable intersection".into());
    }
    let offset = add(
        scale(cross(w, u), dot(sub(b, a), v)),
        scale(cross(u, v), dot(sub(c, a), w)),
    );
    Ok(json!({"point":add(a,scale(offset,1./det))}))
}

fn intersect_line_plane(a: V, b: V, origin: V, normal: V) -> Answer {
    let (u, n) = (unit(sub(b, a))?, unit(normal)?);
    let denom = dot(u, n);
    let h = dot(sub(origin, a), n);
    if denom.abs() <= EPS {
        let kind = if h.abs() <= EPS {
            "coplanar"
        } else {
            "parallel"
        };
        return Ok(json!({"kind":kind}));
    }
    let t = h / denom;
    Ok(json!({"kind":"point","point":add(a,scale(u,t)),"travel":t,
        "onSegment":(-EPS..=length(sub(b,a))+EPS).contains(&t)}))
}

fn closest_lines(a: V, b: V, c: V, d: V) -> Answer {
    let (u, v) = (unit(sub(b, a))?, unit(sub(d, c))?);
    let w = cross(u, v);
    let parallel = length(w) <= EPS;
    let t = if parallel {
        0.
    } else {
        dot(cross(sub(c, a), v), w) / dot(w, w)
    };
    let p = add(a, scale(u, t));
    let q = add(c, scale(v, dot(sub(p, c), v)));
    Ok(json!({"pointAB":p,"pointCD":q,"distance":length(sub(q,p)),"parallel":parallel}))
}

fn project_to_plane(mut points: Vec<V>, origin: V, normal: V) -> Answer {
    let n = unit(normal)?;
    let distances: Vec<_> = points
        .iter_mut()
        .map(|p| {
            let h = dot(sub(*p, origin), n);
            *p = sub(*p, scale(n, h));
            h
        })
        .collect();
    Ok(json!({"points":points,"signedDistances":distances}))
}

fn intersect_plane_sphere(center: V, r: f64, origin: V, normal: V) -> Answer {
    let n = unit(normal)?;
    let d = dot(sub(center, origin), n);
    if d.abs() > r + EPS {
        return Ok(json!({"kind":"empty"}));
    }
    let p = sub(center, scale(n, d));
    if r - d.abs() <= EPS {
        return Ok(json!({"kind":"point","point":p}));
    }
    Ok(json!({"kind":"circle","center":p,"normal":n,"radius":((r-d)*(r+d)).sqrt()}))
}

fn trilaterate(a: V, ra: f64, b: V, rb: f64, c: V, rc: f64) -> Answer {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let x_axis = unit(ab)?;
    let z_axis = unit(cross(x_axis, unit(ac)?))?;
    let y_axis = cross(z_axis, x_axis);
    let d = length(ab);
    let x = 0.5 * (d + (ra - rb) * (ra + rb) / d);
    let y =
        (dot(ac, ac) + (ra - rc) * (ra + rc) - 2. * x * dot(ac, x_axis)) / (2. * dot(ac, y_axis));
    let radial = x.hypot(y);
    if radial > ra + EPS {
        return Ok(json!({"points":[]}));
    }
    let base = add(a, add(scale(x_axis, x), scale(y_axis, y)));
    if ra - radial <= EPS {
        return Ok(json!({"points":[base]}));
    }
    let h = scale(z_axis, ((ra - radial) * (ra + radial)).sqrt());
    Ok(json!({"points":[add(base,h),sub(base,h)]}))
}
