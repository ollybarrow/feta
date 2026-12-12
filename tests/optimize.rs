use feta::{glb, inspect::part_bounds, model::Mesh};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn dirty_mesh() -> Mesh {
    let a = [-1., 2., 3.];
    let b = [1., 2., 3.];
    let c = [-1., 4., 3.];
    let mut mesh = Mesh {
        name: "panel".into(),
        color: [0.25, 0.5, 1., 1.],
        positions: vec![a, b, c, a, a, a, [0., 2., 3.], [99.; 3]],
        normals: vec![[0., 0., 1.]; 8],
        texcoords: vec![[0., 0.]; 8],
        indices: vec![
            0, 1, 2, // front
            1, 2, 3, // cyclic duplicate after welding 3 to 0
            0, 2, 1, // deliberate back
            4, 1, 2, // hard edge
            5, 1, 2, // UV seam
            0, 6, 1, // distinct collinear positions
            0, 0, 1, // repeated index
        ],
        ..Default::default()
    };
    mesh.normals[4] = [0., 1., 0.];
    mesh.texcoords[5] = [1., 1.];
    mesh
}

fn invoke(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_feta"))
        .arg("optimize")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

fn report(dir: &Path, out: &str, packed: bool) -> Value {
    let run = if packed {
        invoke(dir, &["in.glb", "--meshopt", "-o", out])
    } else {
        invoke(dir, &["in.glb", "-o", out])
    };
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    serde_json::from_slice(&run.stdout).unwrap()
}

fn chunks(data: &[u8]) -> (Value, &[u8]) {
    assert_eq!(&data[..4], b"glTF");
    let end = 20 + u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    (
        serde_json::from_slice(&data[20..end]).unwrap(),
        &data[end + 8..],
    )
}

fn check_faces(doc: &Value, bin: &[u8]) {
    let primitive = &doc["meshes"][0]["primitives"][0];
    let accessor = |id: &Value| &doc["accessors"][id.as_u64().unwrap() as usize];
    assert_eq!(accessor(&primitive["indices"])["count"], 12);
    assert_eq!(accessor(&primitive["attributes"]["POSITION"])["count"], 5);
    let row = |id: &Value, i: usize| {
        let a = accessor(id);
        let view = &doc["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
        let offset = |v: &Value| v["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = view["byteStride"].as_u64().unwrap_or(2) as usize;
        &bin[offset(view) + offset(a) + i * stride..]
    };
    let mesh = dirty_mesh();
    let id = |corner: usize| {
        let data = row(&primitive["indices"], corner);
        let i = u16::from_le_bytes(data[..2].try_into().unwrap()) as usize;
        let matches = |key: &str, values: &[f32]| {
            let bytes = row(&primitive["attributes"][key], i);
            let data = &bytes[..4 * values.len()];
            values
                .iter()
                .flat_map(|x| x.to_le_bytes())
                .eq(data.iter().copied())
        };
        (0..mesh.positions.len())
            .find(|&j| {
                matches("POSITION", &mesh.positions[j])
                    && matches("NORMAL", &mesh.normals[j])
                    && matches("TEXCOORD_0", &mesh.texcoords[j])
            })
            .unwrap()
    };
    let mut faces = Vec::new();
    for i in (0..12).step_by(3) {
        let [a, b, c] = [i, i + 1, i + 2].map(id);
        faces.push([a, b, c].min([b, c, a]).min([c, a, b]));
    }
    faces.sort();
    assert_eq!(faces, [[0, 1, 2], [0, 2, 1], [1, 2, 4], [1, 2, 5]]);
}

#[test]
fn cleans_static_triangles_and_roundtrips_both_encodings() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let source = glb::standard(&[&dirty_mesh()]).unwrap();
    fs::write(dir.join("in.glb"), &source).unwrap();
    for packed in [false, true] {
        let out = if packed { "packed.glb" } else { "clean.glb" };
        let report = report(dir, out, packed);
        let data = fs::read(dir.join(out)).unwrap();
        assert_eq!(report["triangles_before"], 7);
        assert_eq!(report["triangles_after"], 4);
        assert_eq!(report["vertices_before"], 8);
        assert_eq!(report["vertices_after"], 5);
        assert_eq!(report["bytes_before"], source.len());
        assert_eq!(report["bytes_after"], data.len());
        assert_eq!(report["meshopt"], packed);
        assert_eq!(fs::read(dir.join("in.glb")).unwrap(), source);
        let (doc, bin) = chunks(&data);
        assert_eq!(doc["materials"], chunks(&source).0["materials"]);
        assert_eq!(doc["meshes"][0]["name"], "panel");
        let parts = part_bounds(&dir.join(out)).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].name, "panel");
        assert_eq!(parts[0].min, [-1., 2., 3.]);
        assert_eq!(parts[0].max, [1., 4., 3.]);
        if packed {
            let ext = "EXT_meshopt_compression";
            let required = doc["extensionsRequired"].as_array().unwrap();
            assert!(required.iter().any(|v| v == ext));
            assert!(required.iter().any(|v| v == "KHR_mesh_quantization"));
            for mode in ["ATTRIBUTES", "TRIANGLES"] {
                assert!(doc["bufferViews"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|v| v["extensions"][ext]["mode"] == mode));
            }
        } else {
            assert!(doc.get("extensionsRequired").is_none());
            check_faces(&doc, bin);
        }
    }
}

#[test]
fn refuses_overwrites_unsupported_attributes_and_empty_results() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let mut mesh = dirty_mesh();
    let source = glb::standard(&[&mesh]).unwrap();
    fs::write(dir.join("keep.glb"), b"existing").unwrap();
    let reject = |input: &[u8], output: &str| {
        fs::write(dir.join("in.glb"), input).unwrap();
        let run = invoke(dir, &["in.glb", "-o", output]);
        assert!(!run.status.success());
        let error: Value = serde_json::from_slice(&run.stderr).unwrap();
        assert_eq!(error["ok"], false);
        assert_eq!(fs::read(dir.join("in.glb")).unwrap(), input);
        assert_eq!(fs::read(dir.join("keep.glb")).unwrap(), b"existing");
        assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
    };
    reject(&source, "in.glb");
    reject(&source, "keep.glb");
    reject(b"invalid", "new.glb");
    let mut custom = source;
    let i = custom.windows(10).position(|w| w == b"TEXCOORD_0").unwrap();
    custom[i..i + 10].copy_from_slice(b"_CUSTOM_UV");
    reject(&custom, "new.glb");
    mesh.indices = vec![0, 6, 1];
    reject(&glb::standard(&[&mesh]).unwrap(), "new.glb");
}

#[test]
fn packed_parts_share_materials_without_collapsing_thin_faces() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let mut thin = dirty_mesh();
    thin.name = "trim".into();
    thin.positions[2][1] = 2.000001;
    thin.indices = vec![0, 1, 2];
    let bytes = glb::standard(&[&dirty_mesh(), &thin]).unwrap();
    fs::write(dir.join("in.glb"), bytes).unwrap();
    let report = report(dir, "out.glb", true);
    assert_eq!(report["materials_before"], 2);
    assert_eq!(report["materials_after"], 1);
    let parts = part_bounds(&dir.join("out.glb")).unwrap();
    assert_eq!(parts.len(), 2);
    let trim = parts.iter().find(|p| p.name == "trim").unwrap();
    assert_eq!(trim.max[1], thin.positions[2][1]);
}
