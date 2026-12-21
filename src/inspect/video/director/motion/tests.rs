use super::*;
use crate::{
    animation::{Key, Track},
    glb,
    inspect::{access::Document, video::preset, World},
    model::Mesh,
};

fn triangle(name: &str) -> Mesh {
    Mesh {
        name: name.into(),
        positions: vec![[0., 0., 1.], [2., 0., 1.], [0., 1., 2.]],
        normals: vec![[0., 0., 1.]; 3],
        color: [1.; 4],
        indices: vec![0, 1, 2],
        ..Default::default()
    }
}

fn animated(base: &[u8], duration: f32) -> Vec<u8> {
    let start = Key {
        rotation: [0., 0., 0.6, 0.8],
        offset: [0., 1., 0.],
        scale: [1., 1.5, 1.],
    };
    let lift = Track {
        name: "lift".into(),
        parent: None,
        nodes: vec![],
        pivot: [0., 0., 0.],
        basis: [0., 0., 0., 1.],
        keys: vec![
            start,
            start,
            Key {
                offset: [1., 3., 0.],
                ..start
            },
        ],
    };
    let hinge = Track {
        name: "hinge".into(),
        parent: Some(0),
        nodes: vec!["tip".into()],
        pivot: [1., 0., 0.],
        basis: [0., 0., 0., 1.],
        keys: vec![
            start,
            start,
            Key {
                rotation: [0., 1., 0., 0.],
                scale: [0.5, 1., 2.],
                ..start
            },
        ],
    };
    animation::encode(base, "Move", &[0., 0.25, duration], &[lift, hinge]).unwrap()
}

fn world(bytes: Vec<u8>) -> World {
    World::from_doc(Document::from_bytes(bytes).unwrap()).unwrap()
}

#[test]
fn tracks_move_the_preposed_mesh_like_native_playback_beyond_the_last_cut() {
    let board = preset("orbit", 0.25, 4).unwrap();
    let (fixed, tip) = (triangle("base"), triangle("tip"));
    let meshes = [&fixed, &tip];
    for base in [
        glb::standard(&meshes).unwrap(),
        glb::packed(&meshes).unwrap(),
    ] {
        let clip = animated(&base, 0.625);
        let video = Video::from_animation(clip.clone(), &board).unwrap();
        assert_eq!(video.frame_count(), 1);
        let output = tracks(&video).unwrap().unwrap();
        assert_eq!(output["fps"], 4);
        assert_eq!(output["duration"], 0.625);
        assert_eq!(output["frames"], 4);
        let tracks = output["tracks"].as_array().unwrap();
        // The animated hierarchy puts tip first in the scene despite its mesh index.
        assert_eq!(video.world.meshes[0].name, "tip");
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[1], Value::Null);
        let data = STANDARD.decode(tracks[0].as_str().unwrap()).unwrap();
        assert_eq!(data.len(), 4 * 48);
        for (i, bytes) in data.chunks_exact(48).enumerate() {
            let mut values = bytes
                .chunks_exact(4)
                .map(|v| f32::from_le_bytes(v.try_into().unwrap()));
            let matrix: Affine =
                std::array::from_fn(|_| std::array::from_fn(|_| values.next().unwrap()));
            if i <= 1 {
                assert_eq!(matrix, ID);
            }
            let [x, y, z, offset] = matrix.map(V::from);
            let native = world(animation::pose(&clip, i as f64 / 4.).unwrap());
            for &index in &native.tris[0].ids {
                let p = video.world.verts[index as usize].p;
                let actual = x * p.0 + y * p.1 + z * p.2 + offset;
                let expected = native.verts[index as usize].p;
                assert!(
                    (actual - expected).array().iter().all(|v| v.abs() < 1e-4),
                    "frame {i}: {actual:?} != {expected:?}"
                );
            }
        }
    }
}

#[test]
fn static_videos_omit_motion_and_excessive_clips_fail_before_sampling() {
    let board = preset("orbit", 1., 60).unwrap();
    let base = glb::standard(&[&triangle("tip")]).unwrap();
    let clip = animated(&base, 601.);
    let moving = Video::from_animation(clip, &board).unwrap();
    assert!(tracks(&moving).unwrap_err().contains("600 seconds"));
    let still = Video::prepare(world(base), &board).unwrap();
    assert!(tracks(&still).unwrap().is_none());

    let mut singular = ID;
    singular[1] = [0.; 3];
    assert!(relative(singular, ID).is_err());
}

#[test]
fn budgets_count_the_full_clip_even_on_short_storyboards() {
    let board = preset("orbit", 1., 60).unwrap();
    let mut parts = vec![triangle("tip")];
    parts.extend((1..28).map(|i| triangle(&format!("fixed-{i}"))));
    let base = glb::standard(&parts.iter().collect::<Vec<_>>()).unwrap();
    let video = Video::from_animation(animated(&base, 600.), &board).unwrap();
    assert!(tracks(&video).unwrap_err().contains("mesh samples"));

    let doc = json!({"nodes":vec![json!({});112]});
    assert_eq!(
        transforms(&doc, 36_001, &mut Vec::new()).unwrap_err(),
        NODE_LIMIT
    );
}
