use super::*;
mod preflight;
use crate::{glb, inspect, model::Mesh};
use serde_json::json;
use std::f64::consts::FRAC_1_SQRT_2 as K;

const REST: Key = Key {
    rotation: [0., 0., 0., 1.],
    offset: [0.; 3],
    scale: [1.; 3],
};

fn triangle() -> Mesh {
    Mesh {
        name: "tip".into(),
        positions: vec![[1., 0., 0.], [2., 0., 0.], [1., 1., 0.]],
        normals: vec![[0., 0., 1.]; 3],
        color: [1.; 4],
        indices: vec![0, 1, 2],
        ..Default::default()
    }
}

fn track() -> Track {
    Track {
        name: "hinge".into(),
        nodes: vec!["tip".into()],
        parent: None,
        pivot: [1., 0., 0.],
        basis: REST.rotation,
        keys: vec![
            REST,
            Key {
                rotation: [0., 0., 1., 0.],
                ..REST
            },
        ],
    }
}

fn bounds(glb: &[u8], expect: [f32; 4]) {
    let f = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(f.path(), glb).unwrap();
    let parts = inspect::part_bounds(f.path()).unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].name, "tip");
    let [x, y, _] = parts[0].min;
    let [u, v, _] = parts[0].max;
    let actual = [x, y, u, v];
    for (a, b) in actual.into_iter().zip(expect) {
        assert!((a - b).abs() < 1e-4, "{actual:?} != {expect:?}");
    }
}

#[test]
fn nested_pose_slerps_about_pivot_and_preserves_geometry_bytes() {
    let mesh = triangle();
    let tracks = [
        Track {
            name: "lift".into(),
            nodes: vec![],
            keys: vec![
                REST,
                Key {
                    offset: [0., 4., 0.],
                    ..REST
                },
            ],
            ..track()
        },
        Track {
            parent: Some(0),
            ..track()
        },
    ];
    for base in [
        glb::standard(&[&mesh]).unwrap(),
        glb::packed(&[&mesh]).unwrap(),
    ] {
        let clip = encode(&base, "Move", &[0., 2.], &tracks).unwrap();
        let (doc, binary) = open(&clip).unwrap();
        let (original, data) = open(&base).unwrap();
        assert!(binary.starts_with(data));
        assert_eq!(doc["nodes"][0], original["nodes"][0]);
        assert_eq!(
            doc["animations"][0]["channels"].as_array().unwrap().len(),
            2
        );
        bounds(&clip, [1., 0., 2., 1.]);
        let p = pose(&clip, 0.5).unwrap();
        let (doc, binary) = open(&p).unwrap();
        assert!(doc.get("animations").is_none());
        assert_eq!(binary, data);
        for key in ["meshes", "accessors", "bufferViews", "buffers"] {
            assert_eq!(doc[key], original[key]);
        }
        let k = K as f32;
        bounds(&p, [1. - k, 1., 1. + k, 1. + k]);
        bounds(&pose(&clip, 1.).unwrap(), [0., 2., 1., 3.]);
        bounds(&pose(&clip, 10.).unwrap(), [0., 3., 1., 4.]);
    }
}

#[test]
fn rotated_basis_stretches_along_local_axis() {
    let base = glb::standard(&[&triangle()]).unwrap();
    let q = [0., 0., K, K];
    let key = Key {
        rotation: q,
        ..REST
    };
    let tracks = [Track {
        basis: q,
        keys: vec![
            key,
            Key {
                scale: [1., 2., 1.],
                ..key
            },
        ],
        ..track()
    }];
    let clip = encode(&base, "Spring", &[0., 1.], &tracks).unwrap();
    bounds(&clip, [1., 0., 2., 1.]);
    bounds(&pose(&clip, 0.5).unwrap(), [1., 0., 2.5, 1.]);
    bounds(&pose(&clip, 1.).unwrap(), [1., 0., 3., 1.]);
}

#[test]
fn stationary_tracks_have_one_valid_channel() {
    let base = glb::packed(&[&triangle()]).unwrap();
    let tracks = [Track {
        keys: vec![REST; 2],
        ..track()
    }];
    let clip = encode(&base, "Hold", &[0., 1.], &tracks).unwrap();
    let doc = open(&clip).unwrap().0;
    assert_eq!(
        doc["animations"][0]["channels"].as_array().unwrap().len(),
        1
    );
    bounds(&pose(&clip, 0.2).unwrap(), [1., 0., 2., 1.]);
}

#[test]
fn malformed_tracks_and_streams_fail_cleanly() {
    let base = glb::standard(&[&triangle()]).unwrap();
    let make = |tracks: &[Track]| encode(&base, "Clip", &[0., 1.], tracks);
    assert!(encode(&base, "Clip", &[0., 0.], &[track()]).is_err());
    assert!(make(&[track(), track()]).is_err());
    assert!(make(&[Track {
        parent: Some(0),
        ..track()
    }])
    .is_err());
    assert!(make(&[Track {
        basis: [0.; 4],
        ..track()
    }])
    .is_err());
    assert!(make(&[Track {
        keys: vec![],
        ..track()
    }])
    .is_err());
    let clip = make(&[track()]).unwrap();
    assert!(pose(&base, 0.).is_err());
    assert!(pose(&clip, f64::NAN).is_err());
    for n in 0..clip.len() {
        assert!(pose(&clip[..n], 0.).is_err());
    }
    let (mut doc, data) = open(&clip).unwrap();
    let last = doc["bufferViews"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap();
    last["byteLength"] = json!(u64::MAX);
    assert!(pose(&save(doc, data).unwrap(), 0.).is_err());
}

#[test]
fn successive_turns_survive_quaternion_sign_flips() {
    let base = glb::packed(&[&triangle()]).unwrap();
    let mut t = track();
    let quarter = |z, w| Key {
        rotation: [0., 0., z, w],
        ..REST
    };
    let cycle = [REST, quarter(K, K), quarter(1., 0.), quarter(-K, K)];
    t.keys = cycle.into_iter().cycle().take(9).collect();
    let times = std::array::from_fn::<_, 9, _>(|i| i as f32);
    let clip = encode(&base, "Spin", &times, &[t]).unwrap();
    let k = K as f32;
    for time in [3.5, 7.5] {
        bounds(&pose(&clip, time).unwrap(), [1., -k, 1. + k, k]);
    }
    bounds(&pose(&clip, 8.).unwrap(), [1., 0., 2., 1.]);
}
