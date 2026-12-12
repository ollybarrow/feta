use super::{Bvh, V};

#[test]
fn handles_back_faces_finite_segments_and_original_indices() {
    let tree = Bvh::build(25, |i| {
        if i == 0 {
            return [V::ZERO; 3];
        }
        let z = V::FRONT * ((i * 5 % 24) as f32);
        [z, z + V(1., 0., 0.), z + V::UP]
    });
    assert!(tree.nodes.len() > 1);
    let origin = V(0.25, 0.5, -2.);
    let dir = V(0., -0., 2.);
    let hit = tree.hit(origin, dir, 1., 1.).unwrap();
    assert_eq!(hit.index, 24);
    assert_eq!(hit.t, 1.);
    assert_eq!(hit.bary, [0.25, 0.25, 0.5]);
    assert!(!tree.occluded(origin, dir, 0., 0.99));
    assert!(tree.occluded(origin, dir, 1., 1.));
    assert_eq!(tree.hit(origin, dir, 1.01, 2.).unwrap().index, 5);
    assert!(tree.hit(origin, dir, 1.5, 1.).is_none());
    let reverse = V(0.25, 0.5, 25.);
    assert_eq!(tree.hit(reverse, -dir, 0., 1.).unwrap().index, 19);
    assert!(!tree.occluded(origin, -dir, 0., f32::INFINITY));
}

#[test]
fn shared_edges_corners_and_parallel_rays() {
    let x = V(1., 0., 0.);
    let y = V::UP;
    let square = [[V::ZERO, x, y], [x, y, x + y]];
    let tree = Bvh::build(2, |i| square[i]);
    for step in 0..=128 {
        let v = step as f32 / 128.;
        let origin = V(1. - v, v, -1.);
        let hit = tree.hit(origin, V::FRONT, 0., f32::INFINITY).unwrap();
        assert_eq!((hit.index, hit.t), (0, 1.));
        assert!(!tree.occluded(origin, x, 0., f32::INFINITY));
    }
    assert!(!tree.occluded(x, x, 0., f32::INFINITY));
    assert!(!tree.occluded(V(-0.01, 0., -1.), V::FRONT, 0., f32::INFINITY));
}

#[test]
fn tiny_and_degenerate_triangles() {
    let none = Bvh::build(123, |_| [V::ZERO, V::FRONT, V::FRONT * 2.]);
    assert!(!none.occluded(V::ZERO, V::FRONT, 0., f32::INFINITY));
    let tiny = Bvh::build(1, |_| [V::ZERO, V::UP * 1e-7, V::FRONT * 1e-7]);
    assert!(tiny.occluded(V(-1., 1e-8, 1e-8), V(1., 0., 0.), 0., 2.));
}

#[test]
fn matches_independent_exhaustive_ray_triangle_queries() {
    let mut seed = 19_u32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed as f32 * (2. / u32::MAX as f32) - 1.
    };
    let mut point = || V(random(), random(), random());
    let tris: Vec<_> = (0..400)
        .map(|_| {
            let p = point();
            [p, p + point() * 0.23, p + point() * 0.23]
        })
        .collect();
    let tree = Bvh::build(tris.len(), |i| tris[i]);
    for _ in 0..1000 {
        let origin = point();
        let dir = point().unit();
        let expected = tris
            .iter()
            .enumerate()
            .filter_map(|(i, &triangle)| {
                let t = moller(triangle, origin, dir)?;
                (0.01..=1.5).contains(&t).then_some((i, t))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let hit = tree.hit(origin, dir, 0.01, 1.5);
        assert_eq!(hit.map(|h| h.index), expected.map(|h| h.0));
        assert_eq!(tree.occluded(origin, dir, 0.01, 1.5), expected.is_some());
        if let Some(h) = hit {
            assert!((h.t as f64 - expected.unwrap().1).abs() < 1e-5);
            let [a, b, c] = tris[h.index];
            let p = a * h.bary[0] + b * h.bary[1] + c * h.bary[2];
            let error = p - (origin + dir * h.t);
            assert!(error.dot(error) < 1e-10);
        }
    }
}

// Double precision Möller–Trumbore, independent of the renderer's ray-space test.
fn moller(tri: [V; 3], origin: V, dir: V) -> Option<f64> {
    type D = [f64; 3];
    let sub = |a: D, b: D| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: D, b: D| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |[x, y, z]: D, [u, v, w]: D| [y * w - z * v, z * u - x * w, x * v - y * u];
    let [a, b, c] = tri.map(|v| v.array().map(f64::from));
    let e = sub(b, a);
    let f = sub(c, a);
    let t = sub(origin.array().map(f64::from), a);
    let d = dir.array().map(f64::from);
    let p = cross(d, f);
    let q = cross(t, e);
    let det = dot(e, p);
    let u = dot(t, p) / det;
    let v = dot(d, q) / det;
    (u >= 0. && v >= 0. && u + v <= 1.).then(|| dot(f, q) / det)
}
