use super::*;
fn quad(mirror: bool) -> Mesh {
    let v = if mirror { [1., 0.] } else { [0., 1.] };
    Mesh {
        name: "Plate".into(),
        color: [1.; 4],
        positions: vec![[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]],
        texcoords: vec![[0., v[0]], [1., v[0]], [1., v[1]], [0., v[1]]],
        indices: vec![0, 1, 2, 0, 2, 3],
        normals: vec![[0., 0., 1.]; 4],
        ..Default::default()
    }
}
#[test]
fn signed_normals_use_the_exported_tangent_basis() {
    for mirror in [true, false] {
        let mut high = quad(mirror);
        high.normals.fill([0., 0.6, 0.8]);
        let mut low = quad(mirror);
        assert!(transfer(&high, &mut low, 8));
        let sign = if mirror { -1. } else { 1. };
        assert_eq!(low.tangents, vec![[1., 0., 0., sign]; 4]);
        let bytes = STANDARD
            .decode(low.surface.normal_png.as_ref().unwrap())
            .unwrap();
        let mut reader = png::Decoder::new(&bytes[..]).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size()];
        reader.next_frame(&mut pixels).unwrap();
        for rgb in pixels.chunks_exact(3) {
            assert_eq!(rgb[0], 128);
            assert!((rgb[1] as f32 - (1. + sign * 0.6) * 127.5).abs() <= 1.);
            assert_eq!(rgb[2], 230);
        }
        crate::glb::encode(&[&low]).unwrap();
        let old = low.surface.clone();
        assert!(!transfer(&high, &mut low, 8));
        assert_eq!(old, low.surface);
    }
}

#[test]
fn unsafe_or_empty_bakes_leave_the_target_unchanged() {
    let mut low = quad(false);
    let mut high = low.clone();
    assert!(!transfer(&high, &mut low, 16));
    high.normals.fill([0., 0.6, 0.8]);
    high.indices.extend_from_slice(&[0, 1, 2]);
    assert!(!transfer(&high, &mut low, 16));
    high.texcoords.clear();
    assert!(!transfer(&high, &mut low, 16));
    assert!(low.surface.normal_png.is_none());
    assert!(low.tangents.is_empty());
}

#[test]
fn bakes_detail_from_vertices_removed_between_uv_corners() {
    let mut low = quad(false);
    let mut high = low.clone();
    high.positions.push([0.5, 0.5, 0.01]);
    high.texcoords.push([0.5, 0.5]);
    high.normals.push([0.6, 0., 0.8]);
    high.indices = vec![0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4];
    assert!(transfer(&high, &mut low, 16));
    let bytes = STANDARD
        .decode(low.surface.normal_png.as_ref().unwrap())
        .unwrap();
    let mut reader = png::Decoder::new(&bytes[..]).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut pixels).unwrap();
    assert!(pixels[3 * (8 * 16 + 8)] > 190);
    assert!(pixels[0] < 140);
    assert_eq!(low.indices.len(), 6);
}
