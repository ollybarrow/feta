use base64::{engine::general_purpose::STANDARD, Engine};
use feta::{
    glb,
    inspect::{import, recover},
    model::{generate, parse_color, Mesh, Part, Scene},
    preview,
    session::Session,
};
use serde_json::{json, Value};

fn part(material: Value) -> Part {
    serde_json::from_value(json!({"name":"tile","material":material,
        "shape":{"type":"box","size":[2,2,2]}}))
    .unwrap()
}

fn model(material: Value) -> Mesh {
    generate(&part(material)).unwrap()
}

fn document(bytes: &[u8]) -> Value {
    let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap());
    serde_json::from_slice(&bytes[20..20 + length as usize]).unwrap()
}

#[test]
fn six_presets_have_distinct_pigments_and_complete_uvs() {
    let scene: Scene = serde_json::from_str(include_str!("../examples/materials.json")).unwrap();
    let mut colors = std::collections::HashSet::new();
    for p in &scene.parts[1..] {
        let m = generate(p).unwrap();
        colors.insert(m.color.map(f32::to_bits));
        assert_eq!(m.texcoords.len(), m.positions.len());
        assert_eq!(m.tangents.len(), m.positions.len());
        assert!(m.surface.textures()[0].is_some());
        assert!(m.surface.textures()[1].is_some());
        assert!(m.surface.textures()[2].is_some());
        for tri in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| m.texcoords[i as usize][0]);
            assert!(
                a.max(b).max(c) - a.min(b).min(c) < 0.05,
                "longitude seam crossed"
            );
        }
    }
    assert_eq!(colors.len(), 6);
}

#[test]
fn named_coat_in_both_encodings_survives_recovery() {
    let tile = model(json!({"preset":"british_racing_green","clearcoat_roughness":0.15}));
    let coat = "KHR_materials_clearcoat";
    for bytes in [
        glb::standard(&[&tile]).unwrap(),
        glb::packed(&[&tile]).unwrap(),
    ] {
        let doc = document(&bytes);
        assert!(doc["extensionsUsed"]
            .as_array()
            .unwrap()
            .contains(&json!(coat)));
        assert!(!doc["extensionsRequired"]
            .as_array()
            .is_some_and(|v| v.contains(&json!(coat))));
        let material = &doc["materials"][0];
        let ext = &material["extensions"][coat];
        assert_eq!(ext["clearcoatFactor"], 1.);
        assert!((ext["clearcoatRoughnessFactor"].as_f64().unwrap() - 0.15).abs() < 1e-6);
        assert_eq!(doc["images"].as_array().unwrap().len(), 3);
        let imported = import::glb(&bytes).unwrap();
        let parts = recover::parts(&imported).unwrap();
        let rebuilt = generate(&parts[0]).unwrap();
        assert_eq!(tile.surface.factors(), rebuilt.surface.factors());
        assert_eq!(tile.color, rebuilt.color);
    }
}

#[test]
fn compact_edits_keep_user_overrides_and_refresh_preset_defaults() {
    let mut s = Session::default();
    s.put(part(json!({"preset":"polished_copper"}))).unwrap();
    let first = preview::png(&s.meshes(), "iso", 96).unwrap();
    s.edit("tile", json!({"material":{"preset":"tyre_rubber"}}))
        .unwrap();
    assert_eq!(s.meshes()[0].surface.factors(), [0., 0.92, 0., 0.]);
    assert_ne!(first, preview::png(&s.meshes(), "iso", 96).unwrap());
    s.edit("tile",json!({"color":"#63FFA0","material":{"preset":"british_racing_green","metallic":0,"roughness":1,"clearcoat":0}})).unwrap();
    assert_eq!(s.meshes()[0].surface.factors(), [0., 1., 0., 0.09]);
    assert_eq!(s.meshes()[0].color, parse_color(Some("#63FFA0")).unwrap());
    assert!(!serde_json::to_string(&s.scene()).unwrap().contains("_png"));
    let old = glb::standard(&s.meshes()).unwrap();
    assert!(s
        .edit("tile", json!({"material":{"detail":{"dirt":1.5}}}))
        .is_err());
    assert_eq!(glb::standard(&s.meshes()).unwrap(), old);
}

#[test]
fn edge_wear_follows_sharp_borders_and_dirt_settles_near_ground() {
    let m = model(json!({"detail":{"edge_wear":1}}));
    let bytes = STANDARD.decode(m.surface.textures()[0].unwrap()).unwrap();
    let mut reader = png::Decoder::new(&bytes[..]).read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size()];
    let width = reader.next_frame(&mut buf).unwrap().width as usize;
    let midpoint = |i: usize, j: usize| {
        let texel =
            |k: usize| ((m.texcoords[i][k] + m.texcoords[j][k]) * 0.5 * width as f32) as usize;
        buf[texel(1) * width + texel(0)]
    };
    // The diagonal between the two coplanar triangles stays pristine.
    assert_eq!(midpoint(0, 2), 255);
    assert!(midpoint(0, 1) < 235);
    let dirty = model(json!({"detail":{"dirt":1}}));
    let lateral = |high: bool| {
        dirty
            .positions
            .iter()
            .enumerate()
            .find_map(|(i, p)| {
                (dirty.normals[i][1] == 0. && (p[1] > 0.) == high).then_some(dirty.colors[i][1])
            })
            .unwrap()
    };
    assert!(lateral(false) < lateral(true));
}

#[test]
fn seed_is_repeatable_and_explicit_maps_take_priority() {
    let recipe = |seed| json!({"detail":{"seed":seed,"paint":0.4,"fingerprints":0.3,"machining":0.2,"scratches":0.7,"fabric":0.1}});
    let original = model(recipe(11));
    assert_eq!(original.surface, model(recipe(11)).surface);
    assert_ne!(
        original.surface.textures()[2],
        model(recipe(42)).surface.textures()[2]
    );
    let mut other = recipe(42);
    other["normal_png"] = json!(original.surface.textures()[2]);
    let replaced = model(other);
    assert_eq!(
        replaced.surface.textures()[2],
        original.surface.textures()[2]
    );
    assert_ne!(
        replaced.surface.textures()[0],
        original.surface.textures()[0]
    );
}

#[test]
fn refuse_unrecognized_presets_details_and_invalid_strengths() {
    for mat in [
        json!({"preset":"cobalt"}),
        json!({"metallic":null}),
        json!({"detail":[]}),
        json!({"detail":{"edge_wear":null}}),
        json!([]),
        json!({"detail":{"dust":0.1}}),
        json!({"detail":{"seed":-1}}),
    ] {
        assert!(serde_json::from_value::<feta::model::Surface>(mat).is_err());
    }
    for mat in [json!({"clearcoat":-0.1}), json!({"detail":{"fabric":1.1}})] {
        assert!(generate(&part(mat)).is_err());
    }
}

#[test]
fn repeated_presets_share_their_baked_images() {
    let a = model(json!({"preset":"brushed_aluminium"}));
    let mut b = model(json!({"preset":"brushed_aluminium"}));
    b.name = "second tile".into();
    for (x, y) in a.surface.textures().into_iter().zip(b.surface.textures()) {
        assert!(std::ptr::eq(x.unwrap(), y.unwrap()));
    }
    let bytes = glb::packed(&[&a, &b]).unwrap();
    let doc = document(&bytes);
    assert_eq!(doc["images"].as_array().unwrap().len(), 3);
    assert_eq!(doc["materials"].as_array().unwrap().len(), 1);
}
