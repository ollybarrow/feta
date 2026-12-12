use super::*;

fn barrel(center: V, axis: V, r: f64, width: f64, segments: usize) -> Mesh {
    let u = unit(cross(axis, [0., 0., 1.])).unwrap();
    let v = cross(axis, u);
    let mut m = Mesh::default();
    for i in 0..segments {
        let (s, c) = (std::f64::consts::TAU * i as f64 / segments as f64).sin_cos();
        let p = add(center, add(scale(u, r * s), scale(v, r * c)));
        for sign in [-0.5, 0.5] {
            m.positions
                .push(add(p, scale(axis, width * sign)).map(|x| x as f32));
        }
        let (a, b) = (2 * i as u32, 2 * ((i + 1) % segments) as u32);
        m.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
    }
    m
}

fn block(center: V, half: V) -> Mesh {
    let mut m = Mesh::default();
    for i in 0..8 {
        let corner = std::array::from_fn(|k| if i & (1 << k) == 0 { half[k] } else { -half[k] });
        m.positions.push(add(center, corner).map(|x| x as f32));
    }
    m
}

const X: V = [1., 0., 0.];

#[test]
fn rotated_scaled_and_offset_pair() {
    let axis = unit([-1., 2., 3.]).unwrap();
    let dir = unit(cross(axis, X)).unwrap();
    for r in [0.005, 0.7, 350.] {
        let a = [1.3, 9.8, -3.];
        let b = add(a, scale(dir, 3. * r));
        let ms = [
            barrel(b, axis, r, 0.35 * r, 20),
            barrel(a, axis, r, 0.35 * r, 24),
        ];
        let wheels = detect(&ms);
        assert_eq!(wheels.len(), 2);
        for w in wheels {
            assert!(dot(w.axis, axis) > 0.99999);
            assert!((w.radius - r).abs() < r * 0.001);
            assert!((w.width - r * 0.35).abs() < r * 0.001);
            let d = sub(w.center, [b, a][w.members[0]]);
            assert!(dot(d, d).sqrt() < r * 0.001);
        }
    }
}

#[test]
fn annuli_spokes_and_tread_roll_while_forks_and_shafts_stay() {
    let mut parts = vec![];
    let mut expected = vec![];
    for z in [0., 5.] {
        let p = [0., 1., z];
        let i = parts.len();
        parts.extend([
            barrel(p, X, 1., 0.25, 32),                 // tyre
            barrel(p, X, 0.72, 0.12, 20),               // rim
            barrel(p, X, 0.18, 0.19, 16),               // hub
            block([0., 1.43, z], [0.012, 0.29, 0.012]), // spoke
            block([0., 2.01, z], [0.09, 0.01, 0.025]),  // tread
            barrel(p, X, 0.04, 0.55, 16),               // long axle
            block([0.22, 1.4, z], [0.03, 0.6, 0.03]),   // fork
            barrel([0.22, 1., z], X, 0.23, 0.06, 32),   // external plate
        ]);
        expected.push((i..i + 5).collect::<Vec<_>>());
    }
    let mut wheels = detect(&parts);
    wheels.sort_by(|a, b| a.center[2].total_cmp(&b.center[2]));
    assert_eq!(wheels.len(), 2);
    for (w, parts) in wheels.iter().zip(expected) {
        assert_eq!(w.members, parts);
        assert!(w.confidence > 0.85);
    }
}

#[test]
fn both_axles_of_cart_and_coaxial_pair() {
    let mut cart = vec![block([0., 0.5, 0.], [1., 0.15, 1.])];
    for z in [-1., 1.] {
        for x in [-1.2, 1.2] {
            cart.push(barrel([x, 0.4, z], X, 0.4, 0.12, 12));
        }
    }
    assert_eq!(detect(&cart[1..3]).len(), 2);
    assert_eq!(detect(&cart).len(), 4);
}

#[test]
fn ignore_ambiguous_single_legs_and_recessed_discs() {
    let wheel = barrel([0.; 3], X, 1., 0.45, 32);
    assert!(detect(std::slice::from_ref(&wheel)).is_empty());
    let clock = barrel([0., 0., 4.], X, 1., 0.4, 32);
    let outside = block([-0.5, 0., 2.], [0.1, 3., 4.]);
    assert!(detect(&[wheel, clock, outside]).is_empty());
    let mut table = vec![block([0., 2., 0.], [2., 0.15, 2.])];
    for z in [-1.5, 1.5] {
        for x in [-1.5, 1.5] {
            table.push(barrel([x, 1., z], [0., 1., 0.], 0.10, 2., 16));
            table.push(barrel([x, 0., z], [0., 1., 0.], 0.15, 0.10, 16));
        }
    }
    assert!(detect(&table).is_empty());
}
#[test]
fn reject_degenerate_and_nonfinite() {
    let mut m = Mesh {
        positions: vec![[2.; 3]; 16],
        ..Mesh::default()
    };
    assert!(detect(std::slice::from_ref(&m)).is_empty());
    m.positions[0][0] = f32::NAN;
    assert!(detect(&[m]).is_empty());
}

#[test]
fn face_detail_and_protruding_hub_require_contact() {
    let mut parts = vec![];
    for z in [0., 4.] {
        let c = [0., 1., z];
        parts.extend([
            barrel(c, X, 1., 0.44, 32),
            barrel(c, X, 0.6, 0.40, 32),
            // One badge touches the rim. The other sits in empty space.
            barrel([0.20, 1.6, z], X, 0.05, 0.04, 32),
            barrel([-0.20, 1.4, z], X, 0.05, 0.04, 32),
            barrel(c, X, 0.17, 0.18, 32),
        ]);
        // A tapered hub crosses the centre plane, expands past the bore
        // and protrudes beyond the face of the tyre.
        let mut hub = barrel([0.085, 1., z], X, 0.23, 0.53, 32);
        for p in &mut hub.positions {
            if p[0] < 0. {
                p[1] = 1. + (p[1] - 1.) * 0.5;
                p[2] = z as f32 + (p[2] - z as f32) * 0.5;
            }
        }
        parts.push(hub);
    }
    let mut wheels = detect(&parts);
    wheels.sort_by(|a, b| a.center[2].total_cmp(&b.center[2]));
    assert_eq!(wheels.len(), 2);
    assert_eq!(wheels[0].members, [0, 1, 2, 4, 5]);
    assert_eq!(wheels[1].members, [6, 7, 8, 10, 11]);
}

#[test]
fn rim_valve_and_cap_follow_while_nearby_hardware_stays() {
    let mut parts = vec![];
    for z in [0., 4.] {
        let c = [0., 1., z];
        let stud = |y| barrel([0., y, z], X, 0.018, 0.032, 12);
        parts.extend([
            barrel(c, X, 1., 0.36, 32),
            barrel(c, X, 0.60, 0.18, 32),
            stud(1.556), // Cap appears before the valve in scene order.
            stud(1.586), // Valve intersects the rim.
            stud(1.526), // Outside the single extra contact hop.
            stud(0.43),  // Close to the opposite side of the rim but floating.
            barrel(c, X, 0.25, 0.24, 32),
            stud(1.25), // Hub and brace.
            stud(0.75), // Hub only.
            barrel([0., 1.46, z], [0., 1., 0.], 0.015, 0.44, 12),
        ]);
    }
    let mut wheels = detect(&parts);
    wheels.sort_by(|a, b| a.center[2].total_cmp(&b.center[2]));
    assert_eq!(wheels.len(), 2);
    assert_eq!(wheels[0].members, [0, 1, 2, 3, 6, 7, 9]);
    assert_eq!(wheels[1].members, [10, 11, 12, 13, 16, 17, 19]);
}
