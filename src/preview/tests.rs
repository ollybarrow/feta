use super::png;
use crate::model::Mesh;

fn face(color: [f32; 4], depths: [f32; 3]) -> Mesh {
    Mesh {
        name: "triangle".into(),
        color,
        positions: vec![
            [-1., -1., depths[0]],
            [1., -1., depths[1]],
            [0., 1., depths[2]],
        ],
        normals: vec![[0., 0., 1.]; 3],
        indices: vec![0, 1, 2],
        ..Default::default()
    }
}

fn pixels(meshes: &[&Mesh], view: &str) -> Vec<u8> {
    let data = png(meshes, view, 96).unwrap();
    let mut reader = png::Decoder::new(&data[..]).read_info().unwrap();
    let mut output = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut output).unwrap();
    assert_eq!(
        (info.width, info.height, info.color_type),
        (96, 96, png::ColorType::Rgb)
    );
    output
}

fn pixel(image: &[u8], x: usize, y: usize) -> [u8; 3] {
    let offset = 3 * (y * 96 + x);
    image[offset..offset + 3].try_into().unwrap()
}

#[test]
fn crossing_triangles_use_per_pixel_depth_and_srgb() {
    let red = face([0.2158605, 0., 0., 1.], [-1., 1., 0.]);
    let blue = face([0., 0., 1., 1.], [0.; 3]);
    for meshes in [[&red, &blue], [&blue, &red]] {
        let image = pixels(&meshes, "front");
        let left = pixel(&image, 34, 64);
        let right = pixel(&image, 62, 64);
        assert!(left[2] > 190 && left[0] == 0);
        assert!((105..=119).contains(&right[0]) && right[2] == 0);
        assert_eq!(pixel(&image, 0, 0), [231, 237, 239]);
    }
}

#[test]
fn four_orthographic_views_center_an_offset_beam() {
    // Each corner is generated in binary order, with X in the least significant bit.
    let mut mesh = face([0.03, 0.03, 0.85, 1.], [0.; 3]);
    mesh.positions = (0..8)
        .map(|i| {
            [
                (i & 1) as f32 * 8. + 26.,
                ((i >> 1) & 1) as f32 * 4. - 5.,
                ((i >> 2) & 1) as f32 + 0.5,
            ]
        })
        .collect();
    mesh.normals = vec![[0., 0., 1.]; 8];
    mesh.indices = vec![
        0, 1, 3, 0, 3, 2, 4, 5, 7, 4, 7, 6, 0, 4, 6, 0, 6, 2, 1, 5, 7, 1, 7, 3, 0, 1, 5, 0, 5, 4,
        2, 3, 7, 2, 7, 6,
    ];
    let bounds = |view| {
        let image = pixels(&[&mesh], view);
        let mut low = [96, 96];
        let mut high = [0, 0];
        for y in 0..96 {
            for x in 0..96 {
                if pixel(&image, x, y) != [231, 237, 239] {
                    low = [low[0].min(x), low[1].min(y)];
                    high = [high[0].max(x + 1), high[1].max(y + 1)];
                }
            }
        }
        assert_eq!([low[0] + high[0], low[1] + high[1]], [96; 2]);
        [high[0] - low[0], high[1] - low[1]]
    };
    let [front, side, top, iso] = ["front", "side", "top", "iso"].map(bounds);
    assert_eq!(front[0], 2 * front[1]);
    assert!((side[1] as f64 / side[0] as f64 - 4.).abs() < 0.25);
    assert!(top[0] > 7 * top[1]);
    assert!(![front, side, top].contains(&iso));
}

#[test]
fn invalid_views_and_meshes_return_errors() {
    let valid = || face([1., 0., 0., 1.], [0.; 3]);
    let m = valid();
    for (view, size) in [("rear", 64), ("front", 63), ("front", 769)] {
        assert!(png(&[&m], view, size).is_err());
    }
    assert!(png(&[], "iso", 64).is_err());
    let mutations: &[fn(&mut Mesh)] = &[
        |m| m.indices[0] = 9,
        |m| m.normals.clear(),
        |m| m.positions[0][0] = f32::NAN,
        |m| m.color[1] = -1.,
    ];
    for mutate in mutations {
        let mut m = valid();
        mutate(&mut m);
        assert!(png(&[&m], "iso", 64).is_err());
    }
}

#[test]
fn translucent_foreground_blends_in_linear_light() {
    let mut glass = face([1., 0., 0., 0.5], [0.1; 3]);
    glass.name = "Red film".into();
    glass.surface.opacity = 0.5;
    let backing = face([0., 0., 1., 1.], [0.; 3]);
    let p = pixel(&pixels(&[&backing, &glass], "front"), 48, 48);
    assert!(p[0] > 135 && p[2] > 135 && p[1] < 100, "{p:?}");
}
