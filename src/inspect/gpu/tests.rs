use super::*;
use std::{env, path::Path, time::Instant};

#[test]
fn linear_readback_preserves_straight_color_at_low_coverage() {
    let encode = |p: [f32; 4]| straight_pixel(p.map(|x| half::f16::from_f32(x).to_bits()));
    assert_eq!(encode([0.; 4]), [0; 4]);
    for a in [0.01, 0.25, 0.5, 1.] {
        assert_eq!(
            encode([a, 0.5 * a, 0., a]),
            [255, 188, 0, (255. * a).round() as u8]
        );
    }
}

#[test]
fn offscreen_backgrounds_preserve_material_opacity_and_msaa_edges() {
    use crate::{glb, inspect::access::Document, session::Session};

    let pane = serde_json::json!({"version":1,"name":"Pane","parts":[
        {"name":"glass","color":"#e95530","material":{"alpha_mode":"blend","opacity":0.5},
         "shape":{"type":"box","size":[1,1,1]}}
    ]});
    let mut session = Session::default();
    session.load(serde_json::from_value(pane).unwrap()).unwrap();
    let doc = Document::from_bytes(glb::standard(&session.meshes()).unwrap()).unwrap();
    let mut world = World::from_doc(doc).unwrap();
    // Present a single constant-color surface, including at partially covered pixels.
    for mat in &mut world.surface.materials {
        mat.unlit = true;
        mat.double = false;
    }
    let sky = Environment::new(V::FRONT, V::UP, 0., None);
    let camera = Camera::new(V::FRONT, V::UP, V::ZERO, 2.).unwrap();
    let draw = |background| render(&world, camera, 65, 61, 0., &sky, background);
    let cutout = match draw(Background::Transparent) {
        Ok(image) => image,
        Err(e) if e.contains("no compatible GPU adapter") => return,
        Err(e) => panic!("{e}"),
    };
    assert_eq!(cutout.pixels[0], [0; 4]);
    let center = cutout.pixels[30 * 65 + 32];
    assert!((127..=128).contains(&center[3]));
    assert!(center[0] > center[2]);
    let edge = cutout
        .pixels
        .iter()
        .find(|p| (1..127).contains(&p[3]))
        .unwrap();
    assert!((0..3).all(|c| center[c].abs_diff(edge[c]) <= 1));
    let solid = draw(Background::Solid([9, 128, 230])).unwrap();
    assert_eq!(solid.pixels[0], [9, 128, 230, 255]);
    assert!(solid.pixels.iter().all(|p| p[3] == 255));
    let blended = solid.pixels[30 * 65 + 32];
    assert!(blended[0] < center[0] && blended[2] > center[2]);
}

/// Exercise the interactive path offscreen, without opening a desktop window.
#[test]
#[ignore = "runs a local GPU benchmark, pass a GLB in FETA_GPU_BENCHMARK"]
fn orbit_throughput() {
    let path =
        env::var("FETA_GPU_BENCHMARK").expect("supply FETA_GPU_BENCHMARK=/path/to/model.glb");
    let world = World::open(Path::new(&path)).unwrap();
    let (device, queue, adapter) = connect(&wgpu::Instance::default(), None).unwrap();
    let format = TextureFormat::Rgba8UnormSrgb;
    let sky = Environment::new(V::FRONT, V::UP, 0., None);
    let scene = Scene::new(device, queue, format, &world, &sky).unwrap();
    let output = texture(
        &scene.device,
        format,
        1280,
        720,
        1,
        TextureUsages::RENDER_ATTACHMENT,
    )
    .create_view(&Default::default());
    let target = scene.target(1280, 720);
    let frame = |angle: f32| {
        let camera = Camera::new(
            V(angle.sin(), 0.4, angle.cos()),
            V::UP,
            world.center,
            world.size * 1.2,
        )
        .unwrap();
        let mut encoder = scene.device.create_command_encoder(&Default::default());
        scene.draw(&mut encoder, &target, &output, camera, 0.);
        scene.queue.submit([encoder.finish()]);
    };
    frame(0.);
    scene.device.poll(wgpu::PollType::Wait).unwrap();
    let start = Instant::now();
    for i in 0..120 {
        frame(i as f32 * std::f32::consts::TAU / 120.);
        if i % 3 == 2 {
            scene.device.poll(wgpu::PollType::Wait).unwrap();
        }
    }
    let elapsed = start.elapsed();
    let info = adapter.get_info();
    eprintln!(
        "{} ({:?}), {} triangles, 120 frames at 1280x720 in {:?}, {:.1} frames/s excluding display",
        info.name,
        info.backend,
        world.tris.len(),
        elapsed,
        120. / elapsed.as_secs_f64()
    );
}
