use super::{math, Mesh};

// Use the UV gradient to orient detail normals. Degenerate UV corners get a
// deterministic axis orthogonal to the vertex normal.
pub fn tangents(mesh: &Mesh) -> Vec<[f32; 4]> {
    use math::{add, cross, dot, scale, sub, unit};
    let mut sums = vec![([0.; 3], [0.; 3]); mesh.positions.len()];
    for tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|n| n as usize);
        let [p, q, r] = [a, b, c].map(|i| mesh.positions[i].map(f64::from));
        let [[u, v], [u1, v1], [u2, v2]] = [a, b, c].map(|i| mesh.texcoords[i].map(f64::from));
        let (du1, dv1, du2, dv2) = (u1 - u, v1 - v, u2 - u, v2 - v);
        let det = du1 * dv2 - dv1 * du2;
        if det.abs() < 1e-12 {
            continue;
        }
        let (e1, e2) = (sub(q, p), sub(r, p));
        let t = scale(sub(scale(e1, dv2), scale(e2, dv1)), 1. / det);
        let bvec = scale(sub(scale(e2, du1), scale(e1, du2)), 1. / det);
        for i in [a, b, c] {
            let (x, y) = &mut sums[i];
            *x = add(*x, t);
            *y = add(*y, bvec);
        }
    }
    mesh.normals
        .iter()
        .zip(sums)
        .map(|(normal, (t, b))| {
            let n = normal.map(f64::from);
            let tangent = unit(sub(t, scale(n, dot(n, t)))).unwrap_or_else(|| {
                let axis = if n[0].abs() < 0.9 {
                    [1., 0., 0.]
                } else {
                    [0., 1., 0.]
                };
                unit(cross(axis, n)).expect("axis orthogonal to a valid normal")
            });
            let sign = if dot(cross(n, tangent), b) < 0. {
                -1.
            } else {
                1.
            };
            [
                tangent[0] as f32,
                tangent[1] as f32,
                tangent[2] as f32,
                sign,
            ]
        })
        .collect()
}
