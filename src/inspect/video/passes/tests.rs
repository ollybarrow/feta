use super::{RenderPasses, Video};
use crate::{inspect::video::Storyboard, session::Session};
use serde_json::{json, Value};

const CENTER: usize = 32 * 64 + 32;

fn video(parts: Value) -> Video {
    let scene = json!({"version":1, "name":"Fixture", "parts":parts});
    let mut session = Session::default();
    session
        .load(serde_json::from_value(scene).unwrap())
        .unwrap();
    let board: Storyboard = serde_json::from_value(json!({
        "fps":2,"size":[64,64],
        "shots":[{"frames":2,"from":[0,0,1],"to":[30,0,1]}]
    }))
    .unwrap();
    Video::from_session(&session, &board).unwrap()
}

fn pixels(bundle: &RenderPasses, name: &str) -> Vec<u8> {
    let mut reader = png::Decoder::new(bundle.images[name].as_slice())
        .read_info()
        .unwrap();
    assert!(reader.info().srgb.is_none());
    assert!(reader.info().gama_chunk.is_none());
    let mut bytes = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut bytes).unwrap();
    bytes
}

fn center_depth(bundle: &RenderPasses) -> u16 {
    let bytes = pixels(bundle, "depth");
    u16::from_be_bytes([bytes[2 * CENTER], bytes[2 * CENTER + 1]])
}

#[test]
fn reconstruct_a_known_surface_in_metres_before_and_after_orbiting() {
    let video = video(json!([{"name":"Block","shape":{"type":"box",
        "center":[0,0,0],"size":[1,1,0.5]}}]));
    let front = video.passes(0, &[], Some(0.5)).unwrap();
    assert_eq!(center_depth(&front), 49152);
    assert_eq!(&pixels(&front, "depth")[..2], &[0, 0]);
    assert_eq!(
        &pixels(&front, "normal")[3 * CENTER..][..3],
        &[128, 128, 255]
    );
    let rotated = video.passes(1, &[], Some(0.5)).unwrap();
    assert_eq!(rotated.metadata["clippedPixels"], 0);
    assert_eq!(rotated.metadata["depthRange"], front.metadata["depthRange"]);
    let camera = &rotated.metadata["camera"];
    let x = 0.5 * camera["width"].as_f64().unwrap() / 64.;
    let z = (f64::from(center_depth(&rotated)) - 32768.) * 0.5 / 32767.;
    let world_z = camera["target_gltf"][2].as_f64().unwrap()
        + x * camera["right_gltf"][2].as_f64().unwrap()
        + z * camera["toward_camera_gltf"][2].as_f64().unwrap();
    assert!((world_z - 0.25).abs() < 0.00001);
    assert_eq!(
        &pixels(&rotated, "normal")[3 * CENTER..][..3],
        &[64, 128, 238]
    );
    let clipped = video.passes(0, &[], Some(0.1)).unwrap();
    assert_eq!(center_depth(&clipped), u16::MAX);
    assert_eq!(
        clipped.metadata["clippedPixels"],
        clipped.metadata["foregroundPixels"]
    );
}

#[test]
fn alpha_tests_choose_one_surface_and_preserve_negative_depth() {
    for (mode, opacity, visible) in [
        ("blend", 0.4, false),
        ("blend", 0.5, true),
        ("mask", 0.6, false),
        ("mask", 0.9, true),
    ] {
        let mut material = json!({"alpha_mode":mode,"opacity":opacity});
        if mode == "mask" {
            material["alpha_cutoff"] = json!(0.75);
        }
        let video = video(json!([
            {"name":"Back","shape":{"type":"box","size":[1,1,0.125],"center":[0,0,-0.25]}},
            {"name":"Window","material":material,
             "shape":{"type":"box","size":[0.75,0.75,0.125],"center":[0,0,0.25]}}
        ]));
        let layers = video.passes(0, &["Window".into()], None).unwrap();
        assert_eq!(layers.metadata["depthRange"], 1.);
        let code = center_depth(&layers);
        assert_ne!(code, 0);
        assert_eq!(code > 32768, visible);
        assert_eq!(
            pixels(&layers, "mask")[CENTER],
            if visible { 255 } else { 0 }
        );
        assert_eq!(
            layers.metadata["parts"][1]["pixels"],
            layers.metadata["maskPixels"]
        );
        assert_eq!(
            &pixels(&layers, "parts")[3 * CENTER..][..3],
            &super::data::color(if visible { 2 } else { 1 })
        );
    }
}

#[test]
fn constant_half_opacity_leaves_no_pinholes_at_the_threshold() {
    let pane = |opacity: f32| {
        video(json!([{
            "name":"Pane","material":{"alpha_mode":"blend","opacity":opacity},
            "shape":{"type":"box","center":[0,0,0],"size":[1,1,0.5]}
        }]))
    };
    let (half, denser) = (pane(0.5), pane(0.6));
    for index in 0..2 {
        let mask = |film: &Video| film.pass(index, "mask", &[], None).unwrap().0;
        assert!(mask(&half) == mask(&denser));
    }
}
