use super::*;
use std::{env, path::Path, time::Instant};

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
