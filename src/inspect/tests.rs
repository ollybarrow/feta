use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};

// Deliberately overlap a mirrored blue triangle and a textured red triangle.
// A fourth, unreachable node checks that fitting only considers the active scene.
fn fixture() -> (tempfile::TempDir, World) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.glb");
    let positions = [[-1_f32, -1., 0.], [1., -1., 0.], [0., 1., 0.]];
    let mut bin: Vec<u8> = positions
        .into_iter()
        .flatten()
        .flat_map(f32::to_le_bytes)
        .collect();
    bin.extend(
        [0.25_f32, 0.5]
            .repeat(3)
            .into_iter()
            .flat_map(f32::to_le_bytes),
    );
    let mut texture = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut texture, 2, 1);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&[255, 0, 0, 0, 255, 0])
            .unwrap();
    }
    let p = |m| json!({"attributes":{"POSITION":0,"TEXCOORD_0":1},"material":m});
    let doc = json!({"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0,1]}],
        "nodes":[{"mesh":0},{"translation":[0,0,1],"children":[2]},{"scale":[-0.4,0.4,1],"mesh":1},{"mesh":0,"translation":[999,0,0]}],
        "meshes":[{"primitives":[p(0)]},{"primitives":[p(1)]}],
        "materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0},"metallicFactor":0}},
                     {"pbrMetallicRoughness":{"baseColorFactor":[0.01,0.01,1,1],"metallicFactor":0}}],
        "images":[{"uri":format!("data:image/png;base64,{}",STANDARD.encode(texture))}],"textures":[{"source":0}],
        "buffers":[{"byteLength":bin.len()}],"bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":24}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"},
                     {"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}]});
    write_glb(&path, &doc, &bin);
    (dir, World::open(&path).unwrap())
}

fn write_glb(path: &Path, doc: &Value, bin: &[u8]) {
    let mut bytes = serde_json::to_vec(doc).unwrap();
    bytes.resize(bytes.len().next_multiple_of(4), b' ');
    let mut file = b"glTF".to_vec();
    for v in [
        2,
        28 + bytes.len() as u32 + bin.len() as u32,
        bytes.len() as u32,
    ] {
        file.extend(v.to_le_bytes());
    }
    file.extend(b"JSON");
    file.extend(bytes);
    file.extend((bin.len() as u32).to_le_bytes());
    file.extend(b"BIN\0");
    file.extend(bin);
    fs::write(path, file).unwrap();
}
#[test]
fn projects_active_scene_transforms_depth_and_embedded_texture() {
    let (_dir, world) = fixture();
    assert_eq!(
        (world.meshes.len(), world.tris.len(), world.size),
        (2, 2, 2.)
    );
    let cam = Camera::new(V::FRONT, V::UP, V::ZERO, 2.2).unwrap();
    let lights = Lights::new(V::FRONT, V::UP, V(1., 0., 0.));
    let shadow = Shadow::new(&world, lights.key, V::UP).unwrap();
    let view = raster::render(&world, &lights, &shadow, cam, 100, 100, Background::Studio);
    let center = view.pixels[50 * 100 + 50];
    assert!(
        center[2] > center[0] + 80,
        "mirrored foreground triangle missing: {center:?}"
    );
    let rear = view.pixels[75 * 100 + 28];
    assert!(
        rear[0] > rear[1] + 80,
        "wrong UV, winding or depth: {rear:?}"
    );
    assert_eq!(view.pixels[0], [78, 90, 103, 255]);
}
#[test]
fn tilted_plane_does_not_shadow_itself() {
    let (_dir, world) = fixture();
    let light = V(1., 0.4, 0.2).unit();
    let shadow = Shadow::new(&world, light, V::UP).unwrap();
    let n = V::FRONT;
    // Sample the unobscured strip outside the smaller foreground triangle, including grazing light.
    for i in 0..32 {
        let x = -0.64 + i as f32 * 0.003;
        let p = V(x, -0.6, 0.);
        assert!(
            shadow.visibility(p, n) > 0.99,
            "unoccluded surface acquired a shadow-map pattern at {x}"
        );
    }
}

#[test]
fn bounds_follow_referenced_geometry_and_scene_instances() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("parts.glb");
    let mut bin: Vec<_> = [
        [0_f32, 0., 0.],
        [2., 0., 0.],
        [0., 1., 0.],
        [0., 0., 3.],
        [99., 99., 99.],    // unused
        [-77., -77., -77.], // degenerate triangle only
    ]
    .into_iter()
    .flatten()
    .flat_map(f32::to_le_bytes)
    .collect();
    bin.extend([0, 1, 2, 5, 5, 5, 0, 2, 3, 0, 0, 0]);
    let doc = json!({
        "asset":{"version":"2.0"},
        "scenes":[{"nodes":[0,1,3]}],
        "nodes":[
            {"mesh":0,"name":"wheel"},
            {"translation":[10,0,2],"children":[2]},
            {"scale":[-2,1,0.5],"mesh":0,"name":"wheel"},
            {"mesh":0,"translation":[0,1,0]},
            {"mesh":0,"translation":[999,0,0]}
        ],
        "meshes":[{"name":"fallback","primitives":[
            {"attributes":{"POSITION":0},"indices":1},
            {"attributes":{"POSITION":0},"indices":2}
        ]}],
        "buffers":[{"byteLength":bin.len()}],
        "bufferViews":[{"buffer":0,"byteLength":72},{"buffer":0,"byteOffset":72,"byteLength":9}],
        "accessors":[
            {"bufferView":0,"count":6,"componentType":5126,"type":"VEC3","min":[-333,-333,-333],"max":[333,333,333]},
            {"bufferView":1,"count":6,"componentType":5121,"type":"SCALAR"},
            {"bufferView":1,"byteOffset":6,"count":3,"componentType":5121,"type":"SCALAR"}
        ]
    });
    write_glb(&path, &doc, &bin);
    let parts = part_bounds(&path).unwrap();
    assert_eq!(parts.len(), 3);
    assert_eq!(parts[0].name, "wheel");
    assert_eq!(parts[0].min, [0., 0., 0.]);
    assert_eq!(parts[0].max, [2., 1., 3.]);
    assert_eq!(parts[1].name, "wheel");
    assert_eq!(parts[1].min, [6., 0., 2.]);
    assert_eq!(parts[1].max, [10., 1., 3.5]);
    assert_eq!(parts[2].name, "fallback");
    assert_eq!(parts[2].min, [0., 1., 0.]);
    assert_eq!(parts[2].max, [2., 2., 3.]);
}

#[test]
fn antialiasing_excludes_hidden_rgb_and_retains_unassociated_colour() {
    let mut im = Image::new(2, 2, [0, 255, 0, 0]);
    im.pixels[0] = [218, 44, 13, 255];
    assert_eq!(im.resolve_four_samples().pixels[0], [218, 44, 13, 64]);

    let mut im = Image::new(2, 2, [0, 255, 0, 0]);
    im.pixels[0] = [255, 0, 0, 255];
    im.pixels[1] = [0, 0, 255, 128];
    let mut pixel = im.resolve_four_samples();
    assert_eq!(pixel.pixels[0], [213, 0, 156, 96]);
    pixel.flatten([0, 0, 0, 255]);
    assert_eq!(pixel.pixels[0], [137, 0, 99, 255]);
}

#[test]
fn alpha_requested_for_fully_opaque_frame_still_writes_rgba() {
    let mut png = Vec::new();
    Image::new(1, 1, [0, 32, 127, 255])
        .encode_png(&mut png, true)
        .unwrap();
    let info = png::Decoder::new(&png[..]).read_info().unwrap();
    assert_eq!(info.info().color_type, png::ColorType::Rgba);
    assert_eq!(Image::decode(&png).unwrap().pixels[0], [0, 32, 127, 255]);
}
