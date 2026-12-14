//! 3MF Core. Keep the assembly together as one build item, with a named
//! mesh and a base material per part. Closed solids and sheets stay distinct.
use super::{archive, rgba8, topology};
use crate::model::Mesh;
use std::fmt::Write;

const TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
</Types>"#;
const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rel0" Target="/3D/3dmodel.model" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>"#;
const HEADER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
<metadata name="Application">Feta</metadata>
<resources>
<basematerials id="1">
"#;

pub(super) fn encode(meshes: &[&Mesh]) -> Result<Vec<u8>, String> {
    grouped(meshes, meshes.len())
}

pub(super) fn grouped(meshes: &[&Mesh], group_size: usize) -> Result<Vec<u8>, String> {
    let xml = model(meshes, group_size)?;
    archive::store(
        &[
            ("[Content_Types].xml", TYPES.as_bytes()),
            ("_rels/.rels", RELS.as_bytes()),
            ("3D/3dmodel.model", xml.as_bytes()),
        ],
        false,
    )
}

fn model(meshes: &[&Mesh], group_size: usize) -> Result<String, String> {
    if group_size == 0 || !meshes.len().is_multiple_of(group_size) {
        return Err("3MF placement groups must have equal nonzero size".into());
    }
    let mut xml = String::from(HEADER);
    let mut names = Vec::new();
    for mesh in meshes {
        if mesh.name.contains(['\u{fffe}', '\u{ffff}']) {
            return Err(format!("part {:?}: invalid XML character", mesh.name));
        }
        let name = mesh
            .name
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;");
        let [r, g, b, a] = rgba8(mesh.color);
        writeln!(
            xml,
            "<base name=\"{name}\" displaycolor=\"#{r:02X}{g:02X}{b:02X}{a:02X}\"/>"
        )
        .unwrap();
        names.push(name);
    }
    xml.push_str("</basematerials>\n");

    let mut id = 2;
    let mut start = id;
    let mut items = String::new();
    for (i, (mesh, name)) in meshes.iter().zip(names).enumerate() {
        let mut part = topology::sew(mesh).map_err(|e| format!("part {:?}: {e}", mesh.name))?;
        // Mixed parts need separate objects, since a 3MF object has one type.
        for (closed, kind) in [(true, "model"), (false, "surface")] {
            if !part.shells.iter().any(|s| s.closed == closed) {
                continue;
            }
            writeln!(
                xml,
                r#"<object id="{id}" type="{kind}" name="{name}" pid="1" pindex="{i}">"#
            )
            .unwrap();
            geometry(&mut xml, &mut part, closed);
            xml.push_str("</object>\n");
            id += 1;
        }
        if (i + 1) % group_size == 0 {
            let build = if id == start + 1 {
                start
            } else {
                writeln!(
                    xml,
                    r#"<object id="{id}" name="Feta assembly"><components>"#
                )
                .unwrap();
                for child in start..id {
                    writeln!(xml, r#"<component objectid="{child}"/>"#).unwrap();
                }
                xml.push_str("</components></object>\n");
                id += 1;
                id - 1
            };
            write!(items, r#"<item objectid="{build}"/>"#).unwrap();
            start = id;
        }
    }
    writeln!(xml, "</resources><build>{items}</build></model>").unwrap();
    Ok(xml)
}

fn geometry(xml: &mut String, part: &mut topology::Part, closed: bool) {
    xml.push_str("<mesh><vertices>\n");
    // Shells can touch on a line. Give each its own range of vertex indices
    // so that a shared geometric edge cannot acquire four incident faces.
    let mut remap = vec![u32::MAX; part.points.len()];
    let mut next = 0;
    for shell in part.shells.iter_mut().filter(|s| s.closed == closed) {
        let first = next;
        for i in shell.faces.iter_mut().flatten() {
            let index = &mut remap[*i as usize];
            if *index == u32::MAX || *index < first {
                // Feta is Y-up, 3MF is Z-up. A quarter turn keeps winding.
                let [x, y, z] = part.points[*i as usize];
                writeln!(xml, r#"<vertex x="{x}" y="{}" z="{y}"/>"#, -z).unwrap();
                *index = next;
                next += 1;
            }
            *i = *index;
        }
    }
    xml.push_str("</vertices><triangles>\n");
    for shell in part.shells.iter().filter(|s| s.closed == closed) {
        for [a, b, c] in &shell.faces {
            writeln!(xml, r#"<triangle v1="{a}" v2="{b}" v3="{c}"/>"#).unwrap();
        }
    }
    xml.push_str("</triangles></mesh>\n");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{generate, Part, Shape};

    fn block() -> Mesh {
        generate(&Part {
            name: "A & \"B\" <é>".into(),
            shape: Shape::Box {
                center: [0.; 3],
                size: [0.25, 0.5, 1.],
            },
            color: Some("#ee7700".into()),
            material: None,
        })
        .unwrap()
    }

    #[test]
    fn named_assembly_has_welded_solids_display_colours_and_z_up_millimetres() {
        let solid = block();
        let sheet = Mesh {
            name: "film".into(),
            positions: vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]],
            indices: vec![0, 1, 2],
            color: [1., 1., 1., 0.5],
            ..Mesh::default()
        };
        let xml = model(&[&solid, &sheet], 2).unwrap();
        assert!(xml.contains(
            r##"<base name="A &amp; &quot;B&quot; &lt;é&gt;" displaycolor="#EE7700FF"/>"##
        ));
        assert!(xml.contains(r##"<base name="film" displaycolor="#FFFFFF80"/>"##));
        assert_eq!(xml.matches("<vertex ").count(), 8 + 3);
        assert_eq!(xml.matches("<triangle ").count(), 12 + 1);
        assert!(xml.contains(r#"<vertex x="125" y="-500" z="250"/>"#));
        assert!(xml.contains(r#"<object id="2" type="model""#));
        assert!(xml.contains(r#"<object id="3" type="surface" name="film" pid="1" pindex="1""#));
        assert_eq!(xml.matches("<component ").count(), 2);
        assert!(xml.contains(r#"<build><item objectid="4"/></build>"#));
        assert_eq!(encode(&[&solid]).unwrap(), encode(&[&solid]).unwrap());
    }

    #[test]
    fn plate_build_items_keep_their_own_components() {
        let solid = block();
        let objects = [&solid; 4];
        let xml = model(&objects, 2).unwrap();
        assert_eq!(xml.matches("<item ").count(), 2);
        assert_eq!(xml.matches("<component ").count(), 4);
        assert!(xml.contains(r#"<build><item objectid="4"/><item objectid="7"/></build>"#));
        let xml = model(&objects, 1).unwrap();
        assert_eq!(xml.matches("<item ").count(), 4);
        assert!(!xml.contains("<component "));
    }

    #[test]
    fn touching_shells_do_not_create_four_face_edges() {
        let pair = Mesh {
            name: "pair".into(),
            positions: vec![
                [0.; 3],
                [1., 0., 0.],
                [0., 1., 0.],
                [0., 0., 1.],
                [0.; 3],
                [1., 0., 0.],
                [0., -1., 0.],
                [0., 0., -1.],
            ],
            indices: vec![
                0, 1, 2, 0, 1, 3, 1, 2, 3, 2, 0, 3, 4, 5, 6, 4, 5, 7, 5, 6, 7, 6, 4, 7,
            ],
            ..Mesh::default()
        };
        let xml = model(&[&pair], 1).unwrap();
        assert_eq!(xml.matches("<vertex ").count(), 8);
        assert_eq!(xml.matches("<triangle ").count(), 8);
        assert!(xml.contains(r#"<build><item objectid="2"/></build>"#));
    }
}
