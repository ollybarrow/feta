use super::{fixture, pixels, run};
use png::ColorType::{Rgb, Rgba};
use serde_json::{json, Value};
use std::fs;

#[test]
fn studio_has_clear_corners_opaque_surfaces_and_partial_edges_with_optional_shadows() {
    let tmp = fixture();
    let render = |opts: &[&str]| {
        let mut args = vec![
            "render",
            "box.glb",
            "--size",
            "64x64",
            "--samples",
            "4",
            "-o",
            "out.png",
        ];
        args.extend_from_slice(opts);
        run(tmp.path(), &args, true);
        fs::read(tmp.path().join("out.png")).unwrap()
    };
    let cutout = pixels(&render(&["--transparent"]), Rgba);
    let center = 4 * (32 * 64 + 32);
    assert_eq!(cutout[3], 0);
    assert_eq!(cutout[center + 3], 255);
    assert!(cutout.chunks_exact(4).any(|p| (1..255).contains(&p[3])));

    // A uniformly lit face keeps its full RGB at the silhouette. Only
    // coverage changes, so compositing cannot introduce a dark fringe.
    let face = pixels(
        &render(&["--transparent", "--view", "front", "--bounces", "0"]),
        Rgba,
    );
    let edge = face
        .chunks_exact(4)
        .find(|p| (1..255).contains(&p[3]))
        .unwrap();
    for channel in 0..3 {
        assert!(edge[channel].abs_diff(face[center + channel]) <= 2);
    }

    let shadow = pixels(
        &render(&["--background", "transparent", "--keep-shadow"]),
        Rgba,
    );
    assert_eq!(&shadow[center..center + 4], &cutout[center..center + 4]);
    assert!(cutout
        .chunks_exact(4)
        .zip(shadow.chunks_exact(4))
        .any(|(a, b)| a[3] == 0 && (1..255).contains(&b[3])));

    let solid = pixels(
        &render(&["--background", "#008aFf", "--exposure", "-2"]),
        Rgb,
    );
    assert_eq!(&solid[..3], &[0, 138, 255]);
    assert_eq!(render(&[]), render(&["--background", "studio"]));
}

#[test]
fn studio_resolves_translucent_layers_and_cutouts_even_at_one_sample() {
    let dir = tempfile::tempdir().unwrap();
    let render = |material: Value, count: usize| {
        let parts: Vec<_> = (0..count)
            .map(|i| {
                json!({
                    "name":format!("pane{i}"), "material":material,
                    "shape":{"type":"box","center":[0,0,i as f32 * 0.2],"size":[1,1,0.1]}
                })
            })
            .collect();
        let scene = json!({"version":1,"name":"panes","parts":parts});
        fs::write(dir.path().join("panes.json"), scene.to_string()).unwrap();
        run(
            dir.path(),
            &[
                "preview",
                "panes.json",
                "-o",
                "test.png",
                "--studio",
                "--samples",
                "1",
                "--size",
                "64",
                "--view",
                "front",
                "--transparent",
            ],
            true,
        );
        let image = pixels(&fs::read(dir.path().join("test.png")).unwrap(), Rgba);
        image[4 * (32 * 64 + 30) + 3]
    };
    let blend = json!({"alpha_mode":"blend","opacity":0.5});
    assert_eq!(render(blend.clone(), 1), 128);
    assert_eq!(render(blend, 2), 191);
    assert_eq!(
        render(
            json!({"alpha_mode":"mask","opacity":0.25,"alpha_cutoff":0.5}),
            1
        ),
        0
    );
    assert_eq!(
        render(
            json!({"alpha_mode":"mask","opacity":0.75,"alpha_cutoff":0.5}),
            1
        ),
        255
    );
}
