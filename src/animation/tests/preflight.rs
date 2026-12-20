use super::*;

#[test]
fn a_film_rejects_bad_future_keys_before_rendering_its_opening_pose() {
    let base = glb::standard(&[&triangle()]).unwrap();
    let mut slide = track();
    slide.keys[1] = Key {
        offset: [0., 1., 0.],
        ..REST
    };
    let mut stretch = track();
    stretch.keys[1] = Key {
        scale: [1., 2., 1.],
        ..REST
    };
    for (joint, invalid) in [
        (track(), vec![0.; 4]),
        (slide, vec![f32::NAN; 3]),
        (stretch, vec![0.; 3]),
    ] {
        let mut clip = encode(&base, "clip", &[0., 1.], &[joint]).unwrap();
        assert_eq!(first_pose(&clip).unwrap().1, 1.);
        let last = clip.len() - 4 * invalid.len();
        for (slot, x) in clip[last..].chunks_exact_mut(4).zip(invalid) {
            slot.copy_from_slice(&x.to_le_bytes());
        }
        assert!(pose(&clip, 0.).is_ok());
        assert!(first_pose(&clip).is_err());
    }
}
