use super::{diagnose, draw, Frame, Mesh, EMPTY, VIEWS};

fn panel(left: f32, right: f32, z: f32) -> Mesh {
    Mesh {
        positions: vec![
            [left, -8., z],
            [right, -8., z],
            [right, 8., z],
            [left, 8., z],
        ],
        normals: vec![[0., 0., 1.]; 4],
        color: [1., 0., 0., 1.],
        // Repeat the first triangle to exercise per-part sample deduplication.
        indices: vec![0, 1, 2, 0, 1, 2, 0, 2, 3],
        ..Mesh::default()
    }
}

const FIXED: Frame = Frame {
    target: Some([0.; 3]),
    width: Some(64.),
};

#[test]
fn only_the_nearest_surface_is_credited_for_each_hidden_pixel() {
    let back = panel(-16., 16., -1.);
    let left = panel(-16., 0., 1.);
    let right = panel(0., 16., 1.);
    let d = diagnose(
        &[&left, &right, &back, &left],
        "front",
        64,
        FIXED,
        &mut 1_000_000,
    )
    .unwrap();
    assert_eq!(d.blockers[2], [(0, 256), (1, 256)]);
    assert_eq!(d.blockers[3], [(0, 256)]);
    assert_eq!(d.projected_bounds[2], Some([16, 24, 32, 16]));
    assert_eq!(d.world(31, 32), Some([-0.5, -0.5, 1.]));
    assert_eq!(d.world(0, 0), None);
    assert_eq!(d.world(64, 32), None);
    assert_eq!(d.world(0, usize::MAX), None);
}

#[test]
fn clipping_and_work_limit_are_independent_of_coverage() {
    let inside = panel(-16., 16., 0.);
    let edge = panel(28., 38., 1.);
    let outside = panel(40., 50., 1.);
    let scene = [&inside, &edge, &outside];
    let mut remaining = 1_000_000;
    let d = diagnose(&scene, "front", 64, FIXED, &mut remaining).unwrap();
    assert_eq!(d.clipped, [false, true, true]);
    assert_eq!(d.projected_bounds[1], Some([60, 24, 4, 16]));
    assert_eq!(d.projected_bounds[2], None);
    let mut too_small = 1_000_000 - remaining - 1;
    let result = diagnose(&scene, "front", 64, FIXED, &mut too_small);
    assert_eq!(result.err().unwrap().code, "inspection_budget");
    assert_eq!(too_small, 0);
}

#[test]
fn diagnostic_clipping_allows_only_mesh_roundoff_at_the_frame_edge() {
    let part = serde_json::json!({"name":"plate","shape":{"type":"box","size":[0.1,0.04,0.01]}});
    let plate = crate::model::generate(&serde_json::from_value(part).unwrap()).unwrap();
    let mut budget = 1_000_000;
    let mut frame = Frame {
        width: Some(0.1),
        ..FIXED
    };
    let strict = draw(&[&plate], "front", 64, 1, frame, &mut budget).unwrap();
    assert!(strict.clipped);
    let exact = diagnose(&[&plate], "front", 64, frame, &mut budget).unwrap();
    assert_eq!(exact.clipped, [false]);
    assert!(!exact.raster.clipped);
    assert_eq!(exact.raster.pixels, strict.pixels);
    frame.width = Some(0.099999);
    let narrow = diagnose(&[&plate], "front", 64, frame, &mut budget).unwrap();
    assert_eq!(narrow.clipped, [true]);
    assert!(narrow.raster.clipped);
}

#[test]
fn hit_positions_lie_on_the_box_and_match_the_inspection_mask_from_every_angle() {
    let part = serde_json::json!({"name":"cube","shape":{"type":"box","size":[1.,1.,1.]}});
    let cube = crate::model::generate(&serde_json::from_value(part).unwrap()).unwrap();
    let mut budget = 1_000_000;
    for view in VIEWS {
        let frame = Frame::default();
        let d = diagnose(&[&cube], view, 64, frame, &mut budget).unwrap();
        let mask = draw(&[&cube], view, 64, 1, frame, &mut budget).unwrap();
        assert_eq!(d.raster.pixels, mask.pixels);
        for (i, &id) in mask.pixels.iter().enumerate() {
            let hit = d.world(i % 64, i / 64);
            assert_eq!(id == EMPTY, d.shaded[i][3] == 0);
            assert_eq!(id == EMPTY, hit.is_none());
            if let Some([x, y, z]) = hit {
                assert!((x.abs().max(y.abs()).max(z.abs()) - 0.5).abs() < 1e-8);
            }
        }
    }
}
