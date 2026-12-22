use super::{path::Station, Fault};
use crate::model::{
    loft,
    math::{add, cross, scale, V},
    Mesh,
};
use std::f64::consts::TAU;

// Each station has an outer loop followed by the matching bore loop.
// Reversing the loop order reverses both triangles' winding.
fn bridge(mesh: &mut Mesh, first: usize, next: usize, sides: usize) {
    for j in 0..sides {
        let k = (j + 1) % sides;
        let [a, b, c, d] = [first + j, first + k, next + k, next + j].map(|i| i as u32);
        mesh.indices.extend([a, b, c, a, c, d]);
    }
}

fn rim(mesh: &mut Mesh, base: usize, n: usize, normal: V, start: bool) {
    // Distinct vertices give square-cut ends flat normals. Copying positions
    // exactly preserves the weld between each rim and both curved walls.
    let outer = mesh.positions.len();
    mesh.positions.extend_from_within(base..base + 2 * n);
    mesh.normals
        .extend(std::iter::repeat_n(normal.map(|v| v as f32), 2 * n));
    if start {
        bridge(mesh, outer + n, outer, n);
    } else {
        bridge(mesh, outer, outer + n, n);
    }
}

pub(super) fn build(stations: &[Station], n: usize, outer: f64, inner: f64) -> Result<Mesh, Fault> {
    let circle: Vec<_> = (0..n)
        .map(|i| (TAU * i as f64 / n as f64).sin_cos())
        .collect();
    let count = 2 * n * stations.len();
    let mut mesh = Mesh {
        positions: Vec::with_capacity(count + 4 * n),
        normals: Vec::with_capacity(count + 4 * n),
        indices: Vec::with_capacity(6 * count),
        ..Mesh::default()
    };
    let mut previous = stations[0].tangent;
    let mut u = loft::initial_width(previous);
    for station in stations {
        let base = mesh.positions.len();
        let t = station.tangent;
        u = loft::transport(u, previous, t).ok_or("could not transport tube frame")?;
        let v = cross(t, u);
        for (radius, sign) in [(outer, 1.), (inner, -1.)] {
            for &(s, c) in &circle {
                let normal = add(scale(u, c), scale(v, s));
                let point = add(station.point, scale(normal, radius));
                mesh.positions.push(point.map(|x| (x * 0.001) as f32));
                mesh.normals.push(normal.map(|x| (sign * x) as f32));
            }
        }
        if base > 0 {
            bridge(&mut mesh, base - 2 * n, base, n);
            bridge(&mut mesh, base + n, base - n, n);
        }
        previous = t;
    }
    rim(&mut mesh, 0, n, scale(stations[0].tangent, -1.), true);
    rim(&mut mesh, count - 2 * n, n, previous, false);
    Ok(mesh)
}
