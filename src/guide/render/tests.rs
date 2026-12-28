use super::*;

const TINT: Color = [100, 150, 200];
const FRONT: [f32; 3] = [0., 0., 1.];

fn panel(z: f32, size: f32) -> Mesh {
    Mesh {
        name: "panel".into(),
        positions: vec![
            [-size, -size, z],
            [size, -size, z],
            [size, size, z],
            [-size, size, z],
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Default::default()
    }
}

fn body(mesh: &Mesh, color: Option<Color>) -> Body<'_> {
    Body {
        mesh,
        color,
        offset_mm: [0.; 3],
    }
}

#[test]
fn depth_wins_in_either_order_and_hides_occluded_tags() {
    let a = panel(0., 1.);
    let b = panel(1., 1.);
    let active = || body(&b, Some(TINT));
    let installed = || body(&a, None);
    let first = draw(&[active(), installed()], 96, 96, FRONT, None).unwrap();
    let second = draw(&[installed(), active()], 96, 96, FRONT, None).unwrap();
    assert_eq!(first.rgb, second.rgb);
    assert!(first.anchors[0].is_some());
    assert_eq!(first.anchors[1], None);
    assert_eq!(first.anchors[0], second.anchors[1]);
    for x in 16..80 {
        // A planar quad has a single even side tone across both triangles.
        let i = 3 * (x * 96 + (95 - x));
        assert_eq!(first.rgb[i..i + 3], [87, 131, 174]);
    }
}

#[test]
fn installed_part_remains_visible_through_a_window() {
    let back = panel(0., 1.);
    let mut frame = panel(1., 1.);
    frame.positions.extend(panel(1., 0.5).positions);
    frame.indices.clear();
    for i in 0..4 {
        let j = (i + 1) % 4;
        frame.indices.extend([i, j, j + 4, i, j + 4, i + 4]);
    }
    let active = || body(&frame, Some(TINT));
    let picture = draw(&[body(&back, None), active()], 96, 96, FRONT, None).unwrap();
    let removed = draw(&[active()], 96, 96, FRONT, None).unwrap();
    let center = 3 * (48 * 96 + 48);
    assert_eq!(picture.rgb[center..center + 3], INSTALLED_SIDE);
    assert_eq!(removed.rgb[center..center + 3], PAPER);
    let [x, y] = picture.anchors[1].unwrap();
    assert!(x.abs_diff(48) >= 20 || y.abs_diff(48) >= 20);
}

#[test]
fn projected_arrow_points_down_to_the_final_position() {
    let mesh = panel(0., 0.01);
    let mut moving = body(&mesh, Some(TINT));
    moving.offset_mm = [0., 100., 0.];
    let frame = draw(&[moving], 160, 200, FRONT, None).unwrap();
    let [x, y] = frame.anchors[0].unwrap();
    assert!(y < 50);
    let ink_width = |y: usize| {
        frame.rgb[y * 480..(y + 1) * 480]
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|c| c[0] < 100)
            .count()
    };
    let head = (125..180).map(ink_width).max().unwrap();
    assert!(head > ink_width(90) && ink_width(90) > 0);
    assert!((70..90).contains(&x));
    assert_eq!(ink_width(195), 0);
}

#[test]
fn reject_invisible_motion_invalid_camera_and_cropped_scale() {
    let mesh = panel(0., 1.);
    let mut part = body(&mesh, Some(TINT));
    assert!(draw(&[body(&mesh, None)], 96, 96, [0.; 3], None).is_err());
    assert!(draw(&[body(&mesh, None)], 96, 96, FRONT, Some(100.)).is_err());
    part.offset_mm = [0., 0., 300.];
    assert!(draw(&[part], 96, 96, FRONT, None).is_err());
}

#[test]
fn print_preserves_subpixel_edges_and_screen_averages_them() {
    let mesh = panel(0., 0.02);
    let mut moving = body(&mesh, Some(TINT));
    moving.offset_mm = [62., 80., 0.];
    let image = draw(&[moving], 115, 97, FRONT, None).unwrap();
    assert_eq!(image.print.len(), 230 * 194 * 3);
    assert_eq!(image.rgb.len(), 115 * 97 * 3);
    let mut fine = 0;
    for y in 0..97 {
        for x in 0..115 {
            let p = (2 * y * 230 + 2 * x) * 3;
            let q = p + 230 * 3;
            for k in 0..3 {
                let samples = [p, p + 3, q, q + 3].map(|i| image.print[i + k] as u16);
                let avg = (samples.iter().sum::<u16>() + 2) / 4;
                assert_eq!(image.rgb[(y * 115 + x) * 3 + k] as u16, avg);
                if samples.iter().any(|&c| c != avg) {
                    fine += 1;
                }
            }
        }
    }
    assert!(
        fine > 100,
        "print must retain detail beyond the screen resolution"
    );
}
