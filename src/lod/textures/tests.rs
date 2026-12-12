use super::*;

fn fixture(w: u32, h: u32, count: u8) -> Image {
    let mut n = 1234567u32;
    let data = (0..w * h)
        .flat_map(|_| {
            n = n.wrapping_mul(1664525).wrapping_add(1013904223);
            let v = (n >> 24) as u8 % count;
            [v, v / 2, 255 - v, if v % 2 == 0 { 155 } else { 255 }]
        })
        .collect();
    Image {
        width: w,
        height: h,
        color: ColorType::Rgba,
        data,
    }
}

#[test]
fn palette_keeps_alpha_and_padding_on_odd_width_rows() {
    for n in [1, 2, 3, 4, 7, 16, 23, 255] {
        let image = fixture(31, 19, n);
        let png = palette::encode(&image, 1).unwrap().unwrap();
        let restored = Image::read(&png).unwrap().unwrap();
        assert_eq!(restored.data, image.data);
    }
}

#[test]
fn small_or_normal_assets_are_exact_and_shared_images_count_once() {
    for (w, h, normal) in [(64, 64, false), (129, 77, true)] {
        let original = fixture(w, h, 31);
        let text = STANDARD.encode(original.lossless().unwrap());
        let mut meshes = vec![Mesh::default(); 2];
        meshes[0].surface.base_color_png = Some(text.clone());
        if normal {
            meshes[1].surface.normal_png = Some(text);
        } else {
            meshes[1].surface.metallic_roughness_png = Some(text);
        }
        let size = compress(&mut meshes, 1).unwrap();
        let t = meshes[0].surface.base_color_png.as_ref().unwrap();
        let other = &meshes[1].surface;
        assert_eq!(
            other
                .normal_png
                .as_ref()
                .or(other.metallic_roughness_png.as_ref()),
            Some(t)
        );
        let bytes = STANDARD.decode(t).unwrap();
        assert_eq!(bytes.len(), size);
        let restored = Image::read(&bytes).unwrap().unwrap();
        assert_eq!(restored.data, original.data);
    }
}

#[test]
fn soft_budget_bounds_error_and_keeps_alpha_exact() {
    let original = fixture(127, 93, 77);
    let mut meshes = [Mesh::default()];
    meshes[0].surface.base_color_png = Some(STANDARD.encode(original.lossless().unwrap()));
    let mut exact = meshes.clone();
    let size = compress(&mut exact, usize::MAX).unwrap();
    let reduced = compress(&mut meshes, 1).unwrap();
    assert!(reduced < size);
    let png = STANDARD
        .decode(meshes[0].surface.base_color_png.as_ref().unwrap())
        .unwrap();
    let restored = Image::read(&png).unwrap().unwrap();
    assert_eq!(
        (restored.width, restored.height),
        (original.width, original.height)
    );
    for (i, (&a, &b)) in original.data.iter().zip(&restored.data).enumerate() {
        assert!(a.abs_diff(b) <= if i % 4 == 3 { 0 } else { 23 });
    }
}

#[test]
fn errors_do_not_mutate_maps() {
    let mut meshes = [Mesh::default()];
    meshes[0].surface.base_color_png =
        Some(STANDARD.encode(fixture(128, 80, 7).lossless().unwrap()));
    meshes[0].surface.normal_png = Some(String::from("broken"));
    let old = meshes[0].surface.clone();
    assert!(compress(&mut meshes, 1).is_err());
    assert_eq!(meshes[0].surface, old);
    assert_eq!(compress(&mut [], 100).unwrap(), 0);
}
