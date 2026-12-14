use super::*;
use feta::{exchange::Format, inspect::import, model::Shape};

const CUBE: &str = "o brick
v 0 0 0
v 1 0 0
v 1 2 0
v 0 2 0
v 0 0 3
v 1 0 3
v 1 2 3
v 0 2 3
f 4 3 2 1
f 5 6 7 8
f 1 2 6 5
f 4 8 7 3
f 1 5 8 4
f -7 -6 -2 -3 # relative indices
";

#[test]
fn geometry_exports_round_trip_with_the_same_scale_and_winding() {
    let cube = &obj::parse(CUBE.as_bytes()).unwrap()[0];
    let from_obj = obj::parse(&Format::Obj.encode(&[cube]).unwrap()).unwrap();
    let from_stl = stl::parse(&Format::Stl.encode(&[cube]).unwrap()).unwrap();
    assert_eq!(from_obj[0].name, cube.name);
    for meshes in [from_obj, from_stl] {
        assert_eq!(meshes.len(), 1);
        assert_eq!(meshes[0].positions, cube.positions);
        assert_eq!(meshes[0].indices, cube.indices);
        assert_eq!(meshes[0].normals, cube.normals);
    }
}

#[test]
fn obj_faces_recover_as_an_editable_metre_box() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("brick.OBJ");
    std::fs::write(&file, CUBE).unwrap();
    let glb = read(file.to_str().unwrap()).unwrap();
    let result = feta::reverse::reconstruct_glb(&glb, 0.05, false).unwrap();
    let item = &result.snapshot.scene.parts[0];
    assert_eq!(item.name, "brick");
    assert_eq!(
        item.shape,
        Shape::Box {
            center: [0.5, 1., 1.5],
            size: [1., 2., 3.]
        }
    );
    let copy = folder.path().join("brick.glb");
    std::fs::write(&copy, &glb).unwrap();
    assert_eq!(read(copy.to_str().unwrap()).unwrap(), glb);
}

#[test]
fn obj_objects_and_attributes_use_global_independent_indices() {
    let src = b"v 0 0 0\nv 2 0 0\nv 0 1 0\nv 0 0 1
vn 0 0 2
vt 0 0
vt 1 0
vt 0 1
o decal
f 2/2/1 3/3/1 1/1/1
o corner
s 7
f 1 2 3
f 1 3 4
";
    let ms = obj::parse(src).unwrap();
    assert_eq!(ms.len(), 2);
    assert_eq!(ms[0].texcoords, [[1., 0.], [0., 1.], [0., 0.]]);
    assert_eq!(ms[0].normals, [[0., 0., 1.]; 3]);
    assert_eq!(ms[1].name, "corner");
    assert_eq!(ms[1].normals.len(), 4);
    assert!((ms[1].normals[0][2] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
}

#[test]
fn reject_obj_data_that_cannot_be_preserved() {
    for record in [
        "mtllib color.mtl",
        "usemtl red",
        "v 0 0 0 1 0 0",
        "f 0 2 3",
        "f 1 2 -20",
        "v NaN 0 1",
        "f 1 2 4 3",
        "f 1 2 3 5",
        "f 1 2 2",
        "l 1 2",
        "f 2/1 3/1 4/1",
    ] {
        assert!(
            obj::parse(format!("{CUBE}{record}").as_bytes()).is_err(),
            "{record}"
        );
    }
}

fn binary() -> Vec<u8> {
    let mut data = vec![0u8; 80];
    data[..5].copy_from_slice(b"solid");
    data.extend(1u32.to_le_bytes());
    for f in [0f32, 0., 0., 0., 0., 0., 120., 0., 0., 0., 80., 0.] {
        data.extend(f.to_le_bytes());
    }
    data.extend(0u16.to_le_bytes());
    data
}

#[test]
fn both_stl_encodings_use_mm_and_mesh_winding_even_with_zero_normals() {
    let ascii = b"solid plane
facet normal 0 0 0
outer loop
vertex 0 0 0
vertex 1.2e2 0 0
vertex 0 80 0
endloop
endfacet
endsolid plane";
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("plate.StL");
    for data in [binary(), ascii.to_vec()] {
        std::fs::write(&file, data).unwrap();
        let glb = read(file.to_str().unwrap()).unwrap();
        let flat = import::glb(&glb).unwrap();
        assert_eq!(
            flat.meshes[0].positions,
            [[0., 0., 0.], [0.12, 0., 0.], [0., 0.08, 0.]]
        );
        assert_eq!(flat.meshes[0].indices, [0, 1, 2]);
    }
    let mut color = binary();
    *color.last_mut().unwrap() = 128;
    assert!(stl::parse(&color).is_err());
    assert!(stl::parse(&binary()[..130]).is_err());
    assert!(stl::parse(&ascii[..ascii.len() - 16]).is_err());
}
