use super::*;
use crate::animation::Key;

#[test]
fn euler_curves_keep_multiple_turns_through_poles() {
    for axis in 0..3 {
        for step in [-90., 90.] {
            let mut prev = [0.; 3];
            for i in 0..=12 {
                let angle: f64 = step * i as f64;
                let (s, c) = (angle.to_radians() / 2.).sin_cos();
                let mut q = [0., 0., 0., c];
                q[axis] = s;
                let mut expected = [0.; 3];
                expected[axis] = angle;
                prev = euler(q, prev);
                for (value, target) in prev.iter().zip(expected) {
                    assert!((value - target).abs() < 1e-8, "{prev:?} != {expected:?}");
                }
            }
        }
    }
}

#[test]
fn clip_binds_parts_through_parent_and_inverse_pivots() {
    let panel = |name: &str| Mesh {
        name: name.into(),
        positions: vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]],
        indices: vec![0, 1, 2],
        ..Mesh::default()
    };
    let (fixed, slider, link) = (panel("base"), panel("slide"), panel("shaft"));
    let meshes = [&fixed, &slider, &link];
    let rest = Key {
        rotation: [0., 0., 0., 1.],
        offset: [0.; 3],
        scale: [1.; 3],
    };
    let slide = Track {
        name: "slide".into(),
        parent: None,
        nodes: vec!["slide".into()],
        pivot: [0.5, 0., 0.],
        basis: rest.rotation,
        keys: vec![
            rest,
            Key {
                offset: [0.125, 0., 0.],
                ..rest
            },
        ],
    };
    let basis = [0., 0., 1., 0.];
    let stretch = Track {
        name: "stretch".into(),
        parent: Some(0),
        nodes: vec!["shaft".into()],
        pivot: [0., 0.5, 0.],
        basis,
        keys: vec![
            Key {
                rotation: basis,
                ..rest
            },
            Key {
                scale: [1., 1.5, 1.],
                ..rest
            },
        ],
    };
    let tracks = [slide, stretch];
    let text = String::from_utf8(animated(&meshes, "move", &[0., 0.5], &tracks).unwrap()).unwrap();
    assert!(text.contains(r#""AnimStack::move""#));
    assert!(text.contains(r#"Model: 10, "Model::slide_", "Null""#));
    assert!(text.contains(r#"P: "Lcl Translation", "Lcl Translation", "", "A",0,50,0"#));
    for pair in [
        "1,0", "4,11", "7,13", "10,0", "11,10", "12,11", "13,12", "15,14",
    ] {
        assert!(text.contains(&format!("C: \"OO\",{pair}\n")), "{pair}");
    }
    assert_eq!(text.matches("AnimationCurveNode: ").count(), 3);
    assert_eq!(text.matches("a: 0,23093079000\n").count(), 9);
    assert!(text.contains("a: 50,62.5\n"));
    assert!(text.contains("a: 1,1.5\n"));
    assert!(animated(&meshes, "move", &[0., 1e-12], &tracks).is_err());
}
