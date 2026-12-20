use super::*;

#[test]
fn looping_orbit_avoids_repeating_the_first_pose() {
    let mut shot = preset("orbit", 1., 8).unwrap().shots.remove(0);
    assert_eq!(shot.key(0)[0], 0.);
    assert_eq!(shot.key(7)[0], 315.);
    shot.to[0] = -360.;
    assert_eq!(shot.key(7)[0], -315.);
    shot.to[0] = 90.;
    assert_eq!(shot.key(7)[0], 90.);
}

#[test]
fn smooth_cuts_reach_both_endpoints_and_allow_a_single_frame() {
    let mut shot = preset("push", 1., 5).unwrap().shots.remove(0);
    shot.from = [0., 0., 1.];
    shot.to = [64., 16., 2.];
    assert_eq!(shot.key(0), shot.from);
    assert_eq!(shot.key(1), [10., 2.5, 1.15625]);
    assert_eq!(shot.key(4), shot.to);
    shot.frames = 1;
    assert_eq!(shot.key(0), shot.from);
}

#[test]
fn reject_unusable_frame_budgets_and_poses() {
    assert!(preset("push", 0.001, 24).is_err());
    assert!(preset("orbit", 0., 24).is_err());
    let mut board = preset("orbit", 1., 30).unwrap();
    assert_eq!(board.validate().unwrap(), 30);
    board.size = [4096, 4096];
    assert!(board.validate().is_err());
    board.size = [2160, 3840];
    assert!(board.validate().is_ok());
    board.shots[0].frames = 18_001;
    assert!(board.validate().is_err());
    board.shots[0].frames = 30;
    for pose in [[0., 90., 1.], [0., 0., 0.], [f32::NAN, 0., 1.]] {
        board.shots[0].to = pose;
        assert!(board.validate().is_err());
    }
    board.shots[0].to = [45., 15., 1.];
    board.shots[0].background = "transparent".into();
    assert!(board.validate().is_err());
}

#[test]
fn the_product_film_example_resolves_every_cut_including_closeups() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/video");
    let board: Storyboard =
        serde_json::from_slice(&std::fs::read(root.join("ember.json")).unwrap()).unwrap();
    let video = Video::open(&root.join("camera.json"), &board).unwrap();
    assert_eq!(video.frame_count(), 156);
    let parts = crate::inspect::bounds::measure(&video.world).unwrap();
    let [w, h] = board.size;
    let mut first = 0;
    for shot in &board.shots {
        if let Some(name) = &shot.focus {
            let part = parts.iter().find(|part| &part.name == name).unwrap();
            let center = (V::from(part.min) + V::from(part.max)) * 0.5;
            for frame in [first, first + shot.frames - 1] {
                let pixel = video.frames[frame].0.project(center, w, h);
                assert!((pixel.0 - shot.anchor[0] * w as f32).abs() < 0.1);
                assert!((pixel.1 - shot.anchor[1] * h as f32).abs() < 0.1);
            }
        }
        first += shot.frames;
    }
}
