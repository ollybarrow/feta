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
    assert!(xml
        .contains(r##"<base name="A &amp; &quot;B&quot; &lt;é&gt;" displaycolor="#EE7700FF"/>"##));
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
