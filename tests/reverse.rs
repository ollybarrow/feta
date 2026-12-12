use feta::{
    glb,
    inspect::import,
    model::{self, Mesh, Shape},
    reverse::reconstruct_glb,
};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn run(dir: &Path, args: &[&str], ok: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args:?} {out:?}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

#[test]
fn editable_bore_and_pattern_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    fs::write(
        d.join("input.json"),
        include_bytes!("../examples/reverse/pulley.json"),
    )
    .unwrap();
    run(d, &["build", "input.json", "-o", "pulley.glb"], true);
    let args = ["reverse", "pulley.glb", "-o", "out"];
    let r = run(d, &args, true);
    let s = &r["summary"];
    assert_eq!(s["counts"]["lathe"], 2);
    assert_eq!(s["counts"]["radial_pattern"], 1);
    assert_eq!(s["retained"], 0);
    assert!(s["maxPackedGapMm"].as_f64().unwrap() <= 0.1);
    run(d, &args, false);
    run(
        d,
        &[
            "reverse",
            "pulley.glb",
            "--tolerance-mm",
            "NaN",
            "-o",
            "bad",
        ],
        false,
    );
    assert!(!d.join("bad").exists());
    run(d, &["build", "out/scene.json", "-o", "again.glb"], true);
    let before = fs::read(d.join("out/model.glb")).unwrap();
    assert_eq!(before, fs::read(d.join("again.glb")).unwrap());
    let variant = |n: &str, ok| {
        run(
            d,
            &[
                "parametric",
                "out/snapshot.json",
                "out/parameters.json",
                "--set",
                n,
                "-o",
                "variant.json",
            ],
            ok,
        )
    };
    variant("p003.count=4.5", false);
    variant("p003.count=12", true);
    run(d, &["build", "variant.json", "-o", "variant.glb"], true);
    let after = fs::read(d.join("variant.glb")).unwrap();
    let a = import::glb(&before).unwrap();
    let b = import::glb(&after).unwrap();
    for i in 0..2 {
        assert_eq!(a.meshes[i].positions, b.meshes[i].positions);
    }
    assert_eq!(a.meshes[2].indices.len() * 3, b.meshes[2].indices.len() * 2);
    let source: Value = serde_json::from_slice(&fs::read(d.join("variant.json")).unwrap()).unwrap();
    assert_eq!(source["scene"]["parts"][0]["shape"]["closed"], true);
}

#[test]
fn preserve_irregular_coloured_triangles_under_tight_limits() {
    let mut m = Mesh {
        name: "engraving".into(),
        color: [1.; 4],
        ..Default::default()
    };
    for i in 0..16 {
        let x = i as f32 * 0.017032;
        m.positions
            .extend([[x, 0., 0.], [x + 0.005672, 0., 0.], [x, 0.004532, 0.]]);
        let start = 3 * i;
        if i % 2 == 0 {
            m.indices.extend([start, start + 1, start + 2]);
            m.normals.extend([[0., 0., 1.]; 3]);
        } else {
            m.indices.extend([start, start + 2, start + 1]);
            m.normals.extend([[0., 0., -1.]; 3]);
        }
    }

    m.colors = vec![[0.2, 0.4, 0.7, 1.]; m.positions.len()];
    let raw = glb::standard(&[&m]).unwrap();
    let r = reconstruct_glb(&raw, 0.0001, false).unwrap();
    assert_eq!(r.report["summary"]["retained"], 1);
    assert_eq!(r.report["summary"]["keptPositions"], 1);
    let mut p = r.snapshot.scene.parts[0].clone();
    let restored = model::generate(&p).unwrap();
    assert_eq!(restored.positions, m.positions);
    assert_eq!(restored.colors, m.colors);
    let Shape::MeshBuffer(ref mut b) = p.shape else {
        panic!("expected buffered mesh")
    };
    b.data.truncate(b.data.len() - 4);
    assert!(model::generate(&p).is_err());
}

#[test]
fn single_combined_mesh_splits_into_two_editable_cuboids() {
    let mut mesh = Mesh {
        name: "pair".into(),
        color: [1.; 4],
        ..Default::default()
    };
    for x in [-2, 2] {
        let p = serde_json::from_value(
            json!({"name":"part","shape":{"type":"box","size":[1,2,3],"center":[x,0,0]}}),
        )
        .unwrap();
        let cube = model::generate(&p).unwrap();
        let base = mesh.positions.len() as u32;
        mesh.positions.extend(cube.positions);
        mesh.normals.extend(cube.normals);
        mesh.indices.extend(cube.indices.iter().map(|i| i + base));
    }
    let bytes = glb::standard(&[&mesh]).unwrap();
    let one = reconstruct_glb(&bytes, 0.1, false).unwrap();
    assert_eq!(one.report["summary"]["retained"], 1);
    let two = reconstruct_glb(&bytes, 0.1, true).unwrap();
    assert_eq!(two.report["summary"]["counts"]["box"], 2);
}
