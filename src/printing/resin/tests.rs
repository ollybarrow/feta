use super::*;
use std::io::Write;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

const CONFIG: &str =
    "layerHeight = 0.05\nusedMaterial = 10\nprintTime = 90\nexpTime = 3\nexpTimeFirst = 24\n";

fn archive(config: &str, masks: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("config.ini", opts).unwrap();
    zip.write_all(config.as_bytes()).unwrap();
    for &(name, data) in masks {
        zip.start_file(name, opts).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn mask(width: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut png = png::Encoder::new(&mut bytes, width, 2);
    png.set_color(png::ColorType::Grayscale);
    png.write_header()
        .unwrap()
        .write_image_data(&vec![127; width as usize * 2])
        .unwrap();
    bytes
}

#[test]
fn reports_slicer_values_and_embeds_numbered_masks_only_on_request() {
    let png = mask(3);
    let data = archive(
        &format!("{CONFIG}materialName = </script><svg>\n"),
        &[
            ("test00001.png", &png),
            ("thumbnail/thumbnail.png", b"ignored"),
            ("test00000.png", &png),
        ],
    );
    let opts = Settings {
        density: 1.25,
        price_kg: 40.,
        ..Default::default()
    };
    let (report, html) = inspect(&data, &opts, true).unwrap();
    assert_eq!(report["pixels"], json!([3, 2]));
    assert_eq!(report["layers"], 2);
    assert_eq!(report["layer_mm"], 0.05);
    assert_eq!(report["time_s"], 90.);
    assert_eq!(report["exposure_s"], 3.);
    assert_eq!(report["initial_exposure_s"], 24.);
    assert_eq!(report["material_ml"], 10.);
    assert_eq!(report["mass_g"], 12.5);
    assert_eq!(report["cost"], 0.5);
    let html = html.unwrap();
    assert!(html.contains(&format!("id=\"mask-0\">{}", STANDARD.encode(&png))));
    assert!(html.contains("id=\"mask-1\""));
    assert!(!html.contains("</script><svg>"));
    assert_eq!(inspect(&data, &opts, false).unwrap(), (report, None));
}

#[test]
fn rejects_missing_mixed_malformed_and_oversize_masks() {
    let a = mask(3);
    let b = mask(4);
    for data in [
        vec![],
        archive(CONFIG, &[]),
        archive(CONFIG, &[("part00001.png", &a)]),
        archive(CONFIG, &[("part00000.png", &a), ("part00001.png", &b)]),
        archive(CONFIG, &[("part00000.png", &a), ("other00000.png", &a)]),
        archive(CONFIG, &[("part00000.png", &a[..a.len() - 2])]),
        archive(CONFIG, &[("part00000.png", &mask(16385))]),
        archive(CONFIG, &[("part20000.png", &a)]),
        archive(CONFIG, &[("../part00000.png", &a)]),
        archive("layerHeight = 0.1\n", &[("part00000.png", &a)]),
        archive(&CONFIG.replace("10", "NaN"), &[("part00000.png", &a)]),
        archive(&format!("{CONFIG}expTime = 0\n"), &[("part00000.png", &a)]),
    ] {
        assert!(inspect(&data, &Settings::default(), false).is_err());
    }
}
