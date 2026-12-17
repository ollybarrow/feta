use super::*;
use crate::{
    exchange::Format,
    model::{self, Part, Shape},
    session::MAX_PARTS,
};
use std::io::{Cursor, Write};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

const FACE: &str = r#"<object id="1" name="Plate"><mesh><vertices>
    <vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/>
</vertices><triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object>"#;
const ITEM: &str = r#"<item objectid="1"/>"#;

fn model(resources: &str, build: &str) -> String {
    format!(
        r#"<model xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
    <resources>{resources}</resources><build>{build}</build></model>"#
    )
}

fn package(xml: &str, target: &str) -> Vec<u8> {
    let rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
      <Relationship Id="part" Target="{target}" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
    </Relationships>"#
    );
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, text) in [("_rels/.rels", rels.as_str()), ("custom/main.model", xml)] {
        zip.start_file(name, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn load(xml: &str) -> Result<Vec<Mesh>, String> {
    read(&package(xml, "/custom/main.model"))
}

#[test]
fn round_trip_named_core_assembly_and_axes() {
    let block = model::generate(&Part {
        name: "A & \"B\" <é>".into(),
        color: Some("#2182FB".into()),
        material: None,
        shape: Shape::Box {
            center: [1., 2., 3.],
            size: [0.5, 1., 2.],
        },
    })
    .unwrap();
    let film = Mesh {
        name: "film".into(),
        color: [0., 1., 0., 0.5],
        positions: vec![[0.; 3], [1., 0., 0.], [0., 0., 1.]],
        indices: vec![0, 1, 2],
        ..Mesh::default()
    };
    let bytes = Format::ThreeMf.encode(&[&block, &film]).unwrap();
    let meshes = read(&bytes).unwrap();
    assert_eq!(meshes.len(), 2);
    assert_eq!(meshes[0].name, block.name);
    assert_eq!(meshes[0].color, block.color);
    assert_eq!(meshes[0].positions.len(), 8);
    assert_eq!(meshes[0].indices.len(), 36);
    assert!(meshes[0].positions.contains(&[1.25, 2.5, 4.]));
    assert_eq!(meshes[1].name, "film");
    assert_eq!(meshes[1].color, [0., 1., 0., 128. / 255.]);
    assert_eq!(meshes[1].positions, film.positions);
}

#[test]
fn deflated_nested_instances_compose_child_first_and_reverse_mirrors() {
    let assembly = r#"<object id="2"><components>
        <component objectid="1" transform="1 0 0 0 1 0 0 0 1 2 3 4"/>
        <component objectid="1"/>
    </components></object>"#;
    let build = r#"<item objectid="2" transform="-2 0 0 0 3 0 0 0 1 10 20 30"/>"#;
    let xml =
        model(&format!("{FACE}{assembly}"), build).replace("<model ", r#"<model unit="inch" "#);
    let meshes = load(&xml).unwrap();
    assert_eq!(meshes.len(), 2);
    assert_eq!(meshes[0].name, "Plate");
    assert_eq!(meshes[1].name, "Plate (2)");
    assert_eq!(
        meshes[0].positions[0],
        [6., 34., -29.].map(|v| (v * 0.0254) as f32)
    );
    assert_eq!(
        meshes[1].positions[0],
        [10., 30., -20.].map(|v| (v * 0.0254) as f32)
    );
    assert_eq!(meshes[0].indices, [0, 2, 1]);
    assert_eq!(meshes[0].normals[0], [0., 1., 0.]);
}

#[test]
fn material_extension_supports_per_corner_colors() {
    let palette = r##"<m:colorgroup id="8"><m:color color="#ff0000"/><m:color color="#0000ff"/></m:colorgroup>"##;
    let object = FACE.replace("<triangle ", r#"<triangle pid="8" p1="0" p2="1" "#);
    let xml = model(&format!("{palette}{object}"), ITEM).replace(
        "<model ",
        &format!(
            r#"<model xmlns:m="{}" requiredextensions="m" "#,
            package::MATERIAL
        ),
    );
    let mesh = load(&xml).unwrap().remove(0);
    assert_eq!(mesh.color, [1.; 4]);
    assert_eq!(
        mesh.colors,
        [[1., 0., 0., 1.], [0., 0., 1., 1.], [1., 0., 0., 1.]]
    );
    assert_eq!(mesh.positions[1], [0.001, 0., 0.]);
}

#[test]
fn rejects_invalid_geometry_cycles_and_extensions() {
    let cycle = r#"<object id="1"><components><component objectid="1"/></components></object>"#;
    let face = model(FACE, ITEM);
    for (xml, error) in [
        (model(cycle, ITEM), "cyclic"),
        (model(FACE, &ITEM.repeat(MAX_PARTS + 1)), "512 parts"),
        (face.replace("v3=\"2\"", "v3=\"3\""), "vertex index"),
        (face.replace("x=\"1\"", "x=\"NaN\""), "non-finite"),
        (face.replace("x=\"1\"", "x=\"0\""), "normal"),
        (
            face.replace("<item ", r#"<item transform="0 0 0 0 1 0 0 0 1 0 0 0" "#),
            "singular",
        ),
        (
            face.replace("<model ", r#"<model requiredextensions="lattice" "#),
            "required extension",
        ),
        (
            face.replace("<mesh>", "<mesh><beamlattice/>"),
            "unsupported element",
        ),
        (format!("<!DOCTYPE model>{face}"), "forbidden"),
        (face.replace("</model>", ""), "incomplete"),
    ] {
        let message = load(&xml).unwrap_err();
        assert!(message.contains(error), "{message}");
    }
}

#[test]
fn bounds_decompression_and_disallows_external_models() {
    let xml = model(FACE, ITEM);
    for path in [
        "/../custom/main.model",
        "file:///tmp/test",
        "https://example.org",
    ] {
        assert!(read(&package(&xml, path)).unwrap_err().contains("unsafe"));
    }
    let large = package(&xml, &"x".repeat(1024 * 1024));
    assert!(read(&large).unwrap_err().contains("exceeds"));
    let mut truncated = package(&xml, "/custom/main.model");
    truncated.truncate(truncated.len() - 10);
    assert!(read(&truncated).is_err());
    let mut budget = Budget::default();
    assert!(budget.vertices(MAX_VERTICES + 1).is_err());
    assert!(budget.triangles(MAX_TRIANGLES + 1).is_err());
}

#[test]
fn omits_explicitly_non_printable_build_items() {
    let refs = r#"<item objectid="1" printable="false"/><item objectid="1" printable="0"/>"#;
    let build = format!(r#"{refs}<item objectid="1" printable="1"/>"#);
    assert_eq!(load(&model(FACE, &build)).unwrap().len(), 1);
    assert!(load(&model(FACE, refs))
        .unwrap_err()
        .contains("no printable"));
}
