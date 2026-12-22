use super::math::{add, cross, dot, scale, sub, unit, V};
use super::Mesh;

type Point = [f64; 2];

pub(crate) fn turn(a: Point, b: Point, c: Point) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn on_segment(a: Point, b: Point, p: Point) -> bool {
    (0..2).all(|i| (a[i].min(b[i])..=a[i].max(b[i])).contains(&p[i]))
}

pub(crate) fn intersects(a: Point, b: Point, c: Point, d: Point) -> bool {
    let [x, y, z, w] = [turn(a, b, c), turn(a, b, d), turn(c, d, a), turn(c, d, b)];
    (x.signum() != y.signum() && z.signum() != w.signum() && [x, y, z, w].iter().all(|v| *v != 0.0))
        || (x == 0.0 && on_segment(a, b, c))
        || (y == 0.0 && on_segment(a, b, d))
        || (z == 0.0 && on_segment(c, d, a))
        || (w == 0.0 && on_segment(c, d, b))
}

// Project the cap to a plane using a cyclic axis pair, preserving its winding.
fn project(points: &[V]) -> Result<(Vec<Point>, V), String> {
    let local: Vec<V> = points.iter().map(|p| sub(*p, points[0])).collect();
    let mut area = [0.; 3];
    for (a, b) in local.iter().zip(local.iter().cycle().skip(1)) {
        area = add(area, cross(*a, *b));
    }
    let normal = unit(area).ok_or("cap polygon has zero area or crosses itself")?;
    let extent = local.iter().flatten().map(|v| v.abs()).fold(0., f64::max);
    if local.iter().any(|&p| dot(p, normal).abs() > extent * 1e-6) {
        return Err(
            "capped section must be planar; disable its cap or provide explicit triangles".into(),
        );
    }
    let axis = (0..3)
        .max_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs()))
        .unwrap();
    let projected = local
        .iter()
        .map(|p| [p[(axis + 1) % 3], p[(axis + 2) % 3] * normal[axis].signum()])
        .collect();
    Ok((projected, normal))
}

pub(crate) fn append(mesh: &mut Mesh, points: &[V], start: bool) -> Result<(), String> {
    let (p, normal) = project(points)?;
    let n = p.len();
    for i in 0..n {
        let next = (i + 1) % n;
        for j in i + 1..n {
            let end = (j + 1) % n;
            if next != j && end != i && intersects(p[i], p[next], p[j], p[end]) {
                return Err("capped section must be a simple polygon".into());
            }
        }
    }
    let offset = mesh.positions.len() as u32;
    for &point in points {
        mesh.vertex(point, if start { scale(normal, -1.) } else { normal });
    }
    let mut perimeter: Vec<usize> = (0..n).collect();
    while perimeter.len() >= 3 {
        let size = perimeter.len();
        let mut ear = None;
        for (i, &b) in perimeter.iter().enumerate() {
            let a = perimeter[(i + size - 1) % size];
            let c = perimeter[(i + 1) % size];
            if turn(p[a], p[b], p[c]) <= 0. {
                continue;
            }
            if perimeter.iter().any(|&k| {
                k != a
                    && k != b
                    && k != c
                    && turn(p[a], p[b], p[k]) >= 0.
                    && turn(p[b], p[c], p[k]) >= 0.
                    && turn(p[c], p[a], p[k]) >= 0.
            }) {
                continue;
            }
            let triangle = if start { [c, b, a] } else { [a, b, c] };
            mesh.indices.extend(triangle.map(|k| offset + k as u32));
            ear = Some(i);
            break;
        }
        perimeter
            .remove(ear.ok_or("cap triangulation failed; check ordering and duplicate vertices")?);
    }
    Ok(())
}
