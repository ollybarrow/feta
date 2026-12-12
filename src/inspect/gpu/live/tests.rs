use super::{LiveMesh, Orbit, TextureFormat, TextureUsages};
use crate::inspect::gpu::{connect, download, texture};

#[test]
fn move_hide_and_restore_live_nodes() {
    let (device, queue, _) = match connect(&wgpu::Instance::default(), None) {
        Ok(values) => values,
        Err(e) if e.contains("no compatible GPU adapter") => return,
        Err(e) => panic!("{e}"),
    };
    let scene = serde_json::from_str(
        r##"{"version":1,"name":"Pair","parts":[
        {"name":"left","color":"#ff0000","shape":{"type":"box","size":[1,1,1],"center":[-1,0,0]}},
        {"name":"right","color":"#0000ff","shape":{"type":"box","size":[1,1,1],"center":[1,0,0]}}
    ]}"##,
    )
    .unwrap();
    let mesh = LiveMesh::from_scene(device.clone(), queue.clone(), scene).unwrap();
    let parts = mesh.nodes();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[1].name, "right");
    assert_eq!(parts[1].center, [1., 0., 0.]);
    assert_eq!(parts[1].extent, [1.; 3]);

    let orbit = Orbit {
        yaw: 0.,
        pitch: 0.2,
        ..Orbit::default()
    };
    let mut target = mesh.target([160, 96]).unwrap();
    let out = texture(
        &device,
        TextureFormat::Rgba8UnormSrgb,
        160,
        96,
        1,
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
    );
    target.view = out.create_view(&Default::default());
    let pixels = || {
        let encoder = device.create_command_encoder(&Default::default());
        download(&device, &queue, encoder, &out).unwrap().pixels
    };
    mesh.draw(&target, orbit, None).unwrap();
    let original = pixels();

    assert!(mesh.draw_animated(&target, orbit, &[]).is_err());
    assert!(mesh
        .draw_animated(&target, orbit, &[[0., 0., 0., -1.]; 2])
        .is_err());
    let view = mesh
        .draw_animated(&target, orbit, &[[0.; 4], [-2., 0.25, 0., 0.5]])
        .unwrap();
    let [u, v] = view.project([-1., 0.25, 0.]);
    assert!(u < 0.5 && v < 0.5);
    let i = (v * 96.) as usize * 160 + (u * 160.) as usize;
    let moved = pixels();
    assert!(original[i][0] > original[i][2]);
    assert!(moved[i][2] > moved[i][0]);
    mesh.draw(&target, orbit, None).unwrap();
    assert!(
        original == pixels(),
        "returning to static must restore shadows and positions"
    );
}
