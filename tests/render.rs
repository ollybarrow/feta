use feta::{
    glb,
    model::{self, Part},
    operations,
    session::Session,
};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn object() -> Part {
    serde_json::from_value(json!({
        "name":"Lacquer","color":"#a63322",
        "material":{"roughness":0.35,"metallic":0.8,"clearcoat":0.8},
        "shape":{"type":"ellipsoid","radii":[0.5,0.5,0.5],"segments":32}
    }))
    .unwrap()
}

fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let mesh = model::generate(&object()).unwrap();
    fs::write(tmp.path().join("demo.glb"), glb::packed(&[&mesh]).unwrap()).unwrap();
    tmp
}

fn run(dir: &Path, args: &[&str], ok: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .args(["render", "demo.glb"])
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args:?} {out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

#[test]
fn still_is_reproducible_and_honors_camera_output_and_exposure() {
    let tmp = fixture();
    let dir = tmp.path();
    let settings = [
        "--studio",
        "--photoreal",
        "--size",
        "96x64",
        "--samples",
        "3",
        "-o",
        "still.png",
    ];
    let report = run(dir, &settings, true);
    assert_eq!(report["bounces"], 2);
    assert_eq!(report["renderer"], "cpu");
    let a = fs::read(dir.join("still.png")).unwrap();
    let png = png::Decoder::new(a.as_slice()).read_info().unwrap();
    assert_eq!((png.info().width, png.info().height), (96, 64));
    assert!(png.info().srgb.is_some());
    run(dir, &settings, true);
    assert_eq!(a, fs::read(dir.join("still.png")).unwrap());
    fs::write(
        dir.join("cam.json"),
        br#"{"width":1.7,"toward_camera":[1,0.2,1],"target":[0.1,0,0]}"#,
    )
    .unwrap();
    for opts in [
        &["--exposure", "-1"],
        &["--camera", "cam.json"],
        &["--fov", "35"],
        &["--rotate", "63"],
    ] {
        let mut altered = settings.to_vec();
        altered.extend(opts);
        run(dir, &altered, true);
        assert_ne!(a, fs::read(dir.join("still.png")).unwrap());
    }
}

#[test]
fn reads_linear_radiance_and_protects_existing_files() {
    let tmp = fixture();
    let dir = tmp.path();
    let options = ["--studio", "--size", "96x64", "--hdri", "light.hdr"];
    let mut bytes = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 2\n".to_vec();
    for x in [[128, 1, 0, 129], [0, 1, 128, 129]] {
        bytes.extend(x);
    }
    fs::write(dir.join("light.hdr"), &bytes).unwrap();
    let report = run(dir, &options, true);
    assert_eq!(report["path"], "demo.png");
    let before = fs::read(dir.join("demo.png")).unwrap();
    run(dir, &options, false);
    bytes.pop();
    fs::write(dir.join("light.hdr"), bytes).unwrap();
    let mut bad = options.to_vec();
    bad.extend(["-o", "demo.png"]);
    run(dir, &bad, false);
    assert_eq!(fs::read(dir.join("demo.png")).unwrap(), before);
}

#[test]
fn rejects_invalid_or_ambiguous_settings() {
    let tmp = fixture();
    for opts in [
        vec!["--size", "9000x100"],
        vec!["--size", "0x1"],
        vec!["--fov", "NaN"],
        vec!["--exposure", "inf"],
        vec!["--samples", "0"],
        vec!["--bounces", "999"],
        vec!["--studio", "--studio"],
        vec!["--gpu", "--photoreal"],
        vec!["--4k", "--size", "80x80"],
        vec!["--interactive", "-o", "out.png"],
        vec!["--studio", "-o", "demo.glb"],
        vec!["--view", "backwards"],
        vec!["--studio", "--focal", "file.json"],
    ] {
        run(tmp.path(), &opts, false);
    }
    assert!(!tmp.path().join("demo.png").exists());
}

#[test]
fn studio_preview_is_the_same_as_rendering_the_exported_model() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut s = Session::default();
    s.put(object()).unwrap();
    let args = json!({"studio":true,"size":64,"view":"side","samples":2,"exposure":0.5});
    let result = operations::run(&mut s, "preview", args).unwrap();
    let tmp = fixture();
    run(
        tmp.path(),
        &[
            "--studio",
            "--view",
            "side",
            "--size",
            "64x64",
            "--samples",
            "2",
            "--exposure",
            "0.5",
        ],
        true,
    );
    let png = fs::read(tmp.path().join("demo.png")).unwrap();
    assert_eq!(STANDARD.encode(png), result["pngBase64"]);
    for bad in [
        json!({"samples":1}),
        json!({"studio":true,"samples":33}),
        json!({"studio":true,"size":769}),
    ] {
        assert!(operations::run(&mut s, "preview", bad).is_err());
    }
}
