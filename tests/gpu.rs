use std::{fs, path::Path, process::Command};

fn run(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn scene(dir: &Path) {
    let source = r##"{"version":1,"name":"Paint","parts":[
        {"name":"swatch","color":"#CF342D","shape":{"type":"box","size":[1,1,0.1]},
        "material":{"metallic":0.12,"roughness":0.4,"clearcoat":0.8,"clearcoat_roughness":0.25}}
    ]}"##;
    fs::write(dir.join("scene.json"), source).unwrap();
    let out = run(dir, &["build", "scene.json", "-o", "paint.glb"]);
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn gpu_options_are_explicit() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    scene(dir);
    for flag in ["--photoreal", "--interactive"] {
        let out = run(
            dir,
            &["render", "paint.glb", "--gpu", flag, "-o", "view.png"],
        );
        assert!(!out.status.success());
        assert!(!dir.join("view.png").exists());
    }
    #[cfg(not(feature = "gpu"))]
    {
        let out = run(dir, &["render", "paint.glb", "--gpu", "-o", "view.png"]);
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("--features gpu"));
        assert!(!dir.join("view.png").exists());
    }
}

#[cfg(feature = "gpu")]
#[test]
fn renders_paint_with_exposure_and_odd_width_hdr() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    scene(dir);
    // An intentionally odd width exercises HDR mip resampling and padded PNG readback.
    let mut sky = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 3 +X 7\n".to_vec();
    sky.extend([128_u8, 128, 128, 128].repeat(3 * 7));
    fs::write(dir.join("soft.hdr"), sky).unwrap();
    let paint = |ev: &str, backend: &str| {
        let out = run(
            dir,
            &[
                "render",
                "paint.glb",
                backend,
                "--size",
                "131x87",
                "--view",
                "front",
                "--hdri",
                "soft.hdr",
                "--rotate",
                "14",
                "--exposure",
                ev,
                "-o",
                "view.png",
            ],
        );
        // Build hosts without any compatible adapter can run the rest of the suite.
        if !out.status.success()
            && String::from_utf8_lossy(&out.stderr).contains("no compatible GPU adapter")
        {
            eprintln!("GPU integration test skipped on this host, no compatible adapter");
            return None;
        }
        assert!(out.status.success(), "{out:?}");
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            report["renderer"],
            if backend == "--gpu" { "wgpu" } else { "cpu" }
        );
        let file = fs::File::open(dir.join("view.png")).unwrap();
        let mut reader = png::Decoder::new(file).read_info().unwrap();
        let mut data = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut data).unwrap();
        assert_eq!((info.width, info.height), (131, 87));
        let i = (43 * 131 + 65) * 3;
        let red = data[i];
        assert!(red > data[i + 1] && red > data[i + 2]);
        Some([red, data[i + 1], data[i + 2]])
    };
    if let Some(low) = paint("-1", "--gpu") {
        let high = paint("1", "--gpu").unwrap();
        assert!(high[0] > low[0]);
        // The flat centre has no occluders or secondary reflections.
        let cpu = paint("1", "--studio").unwrap();
        for (a, b) in cpu.into_iter().zip(high) {
            assert!(a.abs_diff(b) <= 3, "CPU {cpu:?}, GPU {high:?}");
        }
    }
}
