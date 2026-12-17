use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let scene = json!({"version":1,"name":"Plate","unit":"mm","parts":[
        {"name":"plate","shape":{"type":"box","size":[40,20,10]}},
        {"name":"tag","shape":{"type":"box","size":[20,10,2],"center":[0,0,-8]}}
    ]});
    fs::write(dir.path().join("scene.json"), scene.to_string()).unwrap();
    dir
}

fn run(dir: &Path, args: &[&str], success: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .env("FETA_UPDATE_CHECK", "0")
        .arg("visual-review")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        output.status.success(),
        success,
        "{args:?} returned {output:?}"
    );
    if !success {
        let error: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(error["ok"], false);
        if output.stdout.is_empty() {
            return error;
        }
    }
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn point_and_region_queries_round_trip_a_reference_without_inline_images() {
    let dir = fixture();
    let d = dir.path();
    let camera = [
        "scene.json",
        "--view",
        "front",
        "--size",
        "64",
        "--frame-width-m",
        "0.08",
        "--target",
        "-0.001",
        "0",
        "0",
    ];
    let mut args = camera.to_vec();
    args.extend([
        "--require",
        "plate",
        "--point",
        "32",
        "32",
        "--region",
        "28",
        "28",
        "8",
        "8",
        "-o",
        "reference.png",
    ]);
    let report = run(d, &args, true);
    assert_eq!(report["point"]["part"], "plate");
    let z = report["point"]["worldM"][2].as_f64().unwrap();
    assert!((z - 0.005).abs() < 1e-7);
    assert_eq!(report["region"]["backgroundPixels"], 0);
    assert_eq!(report["region"]["bounds"], json!([28, 28, 8, 8]));
    assert!(report.get("pngBase64").is_none());
    let png = fs::read(d.join("reference.png")).unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(report["bytes"], png.len());
    let mut compare = camera.to_vec();
    compare.extend([
        "--reference",
        "reference.png",
        "--reference-mode",
        "alpha",
        "--threshold",
        "128",
        "--color-tolerance",
        "0",
        "--min-region-pixels",
        "1",
    ]);
    let review = run(d, &compare, true);
    assert_eq!(review["comparison"]["pass"], true);
    assert_eq!(review["pass"], true);
    assert!(review.get("pngBase64").is_none());
    assert!(review.get("path").is_none());
}

#[test]
fn failed_checks_still_publish_a_report_and_never_overwrite_an_image() {
    let dir = fixture();
    let d = dir.path();
    let args = [
        "scene.json",
        "--view",
        "front",
        "--require",
        "plate",
        "--require",
        "tag",
        "--annotate",
        "-o",
        "report.png",
    ];
    let report = run(d, &args, false);
    assert_eq!(report["pass"], false);
    assert_eq!(report["path"], "report.png");
    assert!(fs::read(d.join("report.png"))
        .unwrap()
        .starts_with(b"\x89PNG"));
    fs::write(d.join("report.png"), b"keep").unwrap();
    assert_eq!(run(d, &args, false)["ok"], false);
    assert_eq!(fs::read(d.join("report.png")).unwrap(), b"keep");
}

#[test]
fn malformed_options_do_not_publish_output() {
    let dir = fixture();
    let d = dir.path();
    let help = run(d, &["--help"], true);
    assert!(help["usage"].as_str().unwrap().contains("--point"));
    for options in [
        "--size 128 --size 64",
        "--point 1",
        "--region 0 0 0 5",
        "--view nowhere",
        "--target 0 NaN 0",
        "--min-visible-fraction 1.2",
        "--min-visible-pixels 0",
        "--reference-mode light",
        "--threshold 127",
        "--color-tolerance 1",
        "--min-region-pixels 10",
        "--unknown",
    ] {
        let mut args = vec!["scene.json", "-o", "bad.png"];
        args.extend(options.split_whitespace());
        assert_eq!(run(d, &args, false)["ok"], false, "{options}");
    }
    assert_eq!(run(d, &["scene.json", "--annotate"], false)["ok"], false);
    assert_eq!(run(d, &["scene.json", "-o", "bad.jpg"], false)["ok"], false);
    assert!(!d.join("bad.png").exists());
    assert!(!d.join("bad.jpg").exists());
}

#[test]
fn oversized_references_are_rejected_before_the_decoder_runs() {
    let dir = fixture();
    let d = dir.path();
    fs::File::create(d.join("large.png"))
        .unwrap()
        .set_len((8 << 20) + 1)
        .unwrap();
    let result = run(
        d,
        &["scene.json", "--reference", "large.png", "-o", "bad.png"],
        false,
    );
    assert!(result["error"]["message"]
        .as_str()
        .unwrap()
        .contains("8 MiB"));
    assert!(!d.join("bad.png").exists());
}
