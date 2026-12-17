use super::*;
use crate::{inspect::image::Image, model};
use base64::{engine::general_purpose::STANDARD, Engine};

fn frame() -> Raster {
    Raster {
        pixels: vec![EMPTY; 64],
        size: 8,
        visible: Vec::new(),
        projected: Vec::new(),
        margin: 0,
        clipped: false,
        center: [0.; 3],
        width: 1.,
    }
}

fn target(image: &Image) -> Reference {
    let mut bytes = Vec::new();
    image.encode_png(&mut bytes, true).unwrap();
    serde_json::from_value(json!({"imageBase64":STANDARD.encode(bytes)})).unwrap()
}

fn part(name: &str) -> Mesh {
    let p = json!({"name":name,"shape":{"type":"box","size":[1,1,1]}});
    model::generate(&serde_json::from_value(p).unwrap()).unwrap()
}

#[test]
fn shifting_a_matching_silhouette_changes_both_aligned_edges() {
    let mesh = part("screen");
    let mut raster = frame();
    let mut image = Image::new(8, 8, [0; 4]);
    for i in [18, 19, 26, 27] {
        image.pixels[i] = [100, 120, 130, 255];
        raster.pixels[i] = 0;
    }
    let mut input = target(&image);
    input.color_tolerance = Some(0);
    let matched = compare(&input, &[&mesh], &raster, &image.pixels).unwrap();
    assert_eq!(matched["pass"], true);
    assert_eq!(matched["iou"], 1.0);
    image.pixels.rotate_right(1);
    raster.pixels.rotate_right(1);
    let shifted = compare(&input, &[&mesh], &raster, &image.pixels).unwrap();
    assert_eq!(shifted["pass"], false);
    assert_eq!(shifted["commonPixels"], 2);
    assert_eq!(shifted["appearancePixels"], 0);
    assert_eq!(shifted["regions"][0]["bounds"], json!([2, 2, 1, 2]));
    assert_eq!(shifted["regions"][1]["bounds"], json!([4, 2, 1, 2]));
}

#[test]
fn aligned_differences_separate_colour_from_coverage_and_credit_only_visible_parts() {
    let (a, b) = (part("A"), part("B"));
    let mut raster = frame();
    let mut image = Image::new(8, 8, [0; 4]);
    image.pixels[9] = [3, 8, 20, 255];
    image.pixels[28] = [3, 8, 20, 255];
    let mut actual = image.pixels.clone();
    actual[9] = [0; 4];
    actual[28][2] = 22;
    raster.pixels[28] = 1;
    for (i, owner) in [(18, 0), (19, 1), (20, 0), (26, 0)] {
        raster.pixels[i] = owner;
        actual[i] = [10, 0, 0, 255];
    }
    let check = |input: &Reference| compare(input, &[&a, &b], &raster, &actual).unwrap();
    let mut input = target(&image);
    assert_eq!(check(&input)["appearancePixels"], 0);
    input.color_tolerance = Some(2);
    assert_eq!(check(&input)["appearancePixels"], 0);
    input.color_tolerance = Some(1);
    let report = check(&input);
    assert_eq!(report["pass"], false);
    assert_eq!(report["iou"], 1. / 6.);
    assert_eq!(report["extraPixels"], 4);
    assert_eq!(report["missingPixels"], 1);
    assert_eq!(report["appearancePixels"], 1);
    let regions = &report["regions"];
    assert_eq!(regions[0]["kind"], "extra");
    assert_eq!(regions[0]["bounds"], json!([2, 2, 3, 2]));
    assert_eq!(
        regions[0]["parts"],
        json!([{"name":"A","pixels":3},{"name":"B","pixels":1}])
    );
    assert_eq!(regions[1]["kind"], "missing");
    assert_eq!(regions[1]["parts"], json!([]));
    assert_eq!(regions[2]["kind"], "appearance");
    assert_eq!(regions[2]["parts"][0]["name"], "B");
}

#[test]
fn diagonal_pixels_stay_separate_and_noise_filter_preserves_measurements() {
    let mut image = Image::new(8, 8, [0; 4]);
    for (i, pixel) in image.pixels.iter_mut().enumerate() {
        if (i / 8 + i % 8) % 2 == 0 {
            pixel[3] = 255;
        }
    }
    let mut input = target(&image);
    let check = |input: &Reference| compare(input, &[], &frame(), &[[0; 4]; 64]).unwrap();
    let report = check(&input);
    assert_eq!(report["regionCount"], 32);
    assert_eq!(report["truncated"], true);
    assert_eq!(report["regions"].as_array().unwrap().len(), 16);
    assert_eq!(report["regions"][1]["bounds"], json!([2, 0, 1, 1]));
    input.min_region_pixels = Some(2);
    let filtered = check(&input);
    assert_eq!(filtered["pass"], true);
    assert_eq!(filtered["missingPixels"], 32);
    assert_eq!(filtered["regions"], json!([]));
}

#[test]
fn rejects_unknown_fields_bad_images_invalid_sizes_and_invalid_noise_thresholds() {
    for args in [
        json!({"imageBase64":"x","crop":[0,0,1,1]}),
        json!({"imageBase64":"x","colorTolerance":256}),
        json!({"imageBase64":"x","mode":"bright"}),
    ] {
        assert!(serde_json::from_value::<Reference>(args).is_err());
    }
    let mut input = target(&Image::new(8, 7, [0; 4]));
    let check = |input: &Reference| compare(input, &[], &frame(), &[[0; 4]; 64]).unwrap_err();
    assert!(check(&input).message.contains("8 × 8"));
    input.image_base64 = "??".into();
    assert!(check(&input).message.contains("base64"));
    for min in [0, 65] {
        input.min_region_pixels = Some(min);
        assert!(check(&input).message.contains("minRegionPixels"));
    }
}

#[test]
fn wrong_size_is_rejected_from_png_and_jpeg_headers_before_pixel_data() {
    let mut reference = target(&Image::new(8, 7, [0; 4]));
    // PNG signature plus IHDR, and JPEG SOI plus monochrome SOF0.
    // Neither stream contains any compressed pixels.
    let png = STANDARD.decode(&reference.image_base64).unwrap();
    let jpeg = [255, 216, 255, 192, 0, 11, 8, 0, 7, 0, 8, 1, 1, 17, 0];
    for header in [&png[..33], &jpeg[..]] {
        reference.image_base64 = STANDARD.encode(header);
        let err = compare(&reference, &[], &frame(), &[[0; 4]; 64]).unwrap_err();
        assert!(err.message.contains("8 × 8"), "{}", err.message);
    }
}

#[test]
fn aligned_alpha_accepts_empty_and_solid_frames_without_guessing_brightness() {
    let blank = Image::new(8, 8, [0; 4]);
    let opaque = Image::new(8, 8, [64, 88, 200, 255]);
    let full = part("cover");
    let mut raster = frame();
    let empty = target(&blank);
    let report = compare(&empty, &[], &raster, &blank.pixels).unwrap();
    assert_eq!(report["pass"], true);
    assert_eq!(report["iou"], 1.0);
    let mut solid = target(&opaque);
    assert!(compare(&solid, &[], &raster, &blank.pixels).is_err());
    solid.mode = Mode::Alpha;
    let missing = compare(&solid, &[], &raster, &blank.pixels).unwrap();
    assert_eq!(missing["missingPixels"], 64);
    assert_eq!(missing["iou"], 0.0);
    raster.pixels.fill(0);
    let matched = compare(&solid, &[&full], &raster, &opaque.pixels).unwrap();
    assert_eq!(matched["pass"], true);
    let extra = compare(&empty, &[&full], &raster, &opaque.pixels).unwrap();
    assert_eq!(extra["extraPixels"], 64);
    // The separate inspect_views and tracing APIs require a bounded silhouette.
    for image in [&blank, &opaque] {
        let source: crate::operations::vision::mask::Source = serde_json::from_value(
            json!({"imageBase64":target(image).image_base64,"mode":"alpha"}),
        )
        .unwrap();
        assert!(source.decode().is_err());
    }
}
