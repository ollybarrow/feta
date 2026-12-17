use feta::{
    model::{Part, Scene},
    operations::run,
    protocol::schema,
    session::Session,
};
use serde_json::{json, Value};

#[test]
fn scene_default_part_override_and_metre_export_are_order_independent() {
    // The unit follows the parts. A streaming decoder must defer conversion.
    let scene: Scene = serde_json::from_str(
        r#"{"version":1,"name":"fixture","parts":[
            {"name":"plate","shape":{"type":"box","size":[100,10,60],"center":[0,-5,0]}},
            {"name":"pad","shape":{"type":"ellipsoid","radii":[1,2,1],"segments":12},"unit":"inches"},
            {"name":"stop","unit":"m","shape":{"type":"box","size":[1,1,1]}}
        ],"unit":"mm"}"#,
    ).unwrap();
    let wire = serde_json::to_value(&scene).unwrap();
    assert!(wire.get("unit").is_none());
    for part in wire["parts"].as_array().unwrap() {
        assert!(part.get("unit").is_none());
    }
    let plate = &wire["parts"][0]["shape"];
    assert_eq!(plate["size"], json!([0.1, 0.01, 0.06]));
    assert_eq!(plate["center"], json!([0.0, -0.005, 0.0]));
    let pad = &wire["parts"][1]["shape"];
    assert_eq!(pad["radii"], json!([0.0254, 0.0508, 0.0254]));
    assert_eq!(pad["segments"], 12);
    assert_eq!(wire["parts"][2]["shape"]["size"], json!([1.0, 1.0, 1.0]));
    assert_eq!(scene, serde_json::from_value(wire).unwrap());
    let mut session = Session::default();
    session.load(scene).unwrap();
    let mesh = &session.inspect(Some("plate")).unwrap()["mesh"];
    assert!((mesh["max"][0].as_f64().unwrap() - 0.05).abs() < 1e-8);
}

#[test]
fn convert_lengths_without_changing_angles_axes_or_vertex_attributes() {
    let mesh = json!({"type":"mesh","positions":[[0,0,0],[50,0,0],[0,50,0]],
        "normals":[[0,0,1],[0,0,1],[0,0,1]],"texcoords":[[0,0],[1,0],[0,1]],
        "colors":[[1,0,0,1],[0,1,0,1],[0,0,1,1]],"indices":[0,1,2]});
    let scene: Scene =
        serde_json::from_value(json!({"version":1,"name":"parts","unit":"cm","parts":[
            {"name":"lathe","shape":{"type":"lathe","origin":[-50,0,0],"axis":[0,1,0],
                "profile":[[-50,0],[0,25],[50,0]],"segments":8}},
            {"name":"loft","shape":{"type":"loft","rings":[{"center":[0,0,0],"radius":[25,25]},
                {"center":[0,50,0],"radius":[25,25],"twist":30}]}},
            {"name":"section","shape":{"type":"section_loft","sections":[
                [[0,0,0],[50,0,0],[0,50,0]],[[0,0,25],[50,0,25],[0,50,25]]]}},
            {"name":"copies","shape":{"type":"radial_pattern","origin":[50,0,0],
                "axis":[0,0,2],"count":2,"shape":mesh}}
        ]}))
        .unwrap();
    let shapes = scene
        .parts
        .iter()
        .map(|p| serde_json::to_value(&p.shape).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(shapes[0]["origin"][0], -0.5);
    assert_eq!(shapes[0]["axis"][1], 1.0);
    assert_eq!(
        shapes[0]["profile"],
        json!([[-0.5, 0.0], [0.0, 0.25], [0.5, 0.0]])
    );
    assert_eq!(shapes[1]["rings"][1]["center"][1], 0.5);
    assert_eq!(shapes[1]["rings"][1]["radius"], json!([0.25, 0.25]));
    assert_eq!(shapes[1]["rings"][1]["twist"], 30.0);
    assert_eq!(shapes[2]["sections"][1][1], json!([0.5, 0.0, 0.25]));
    assert_eq!(shapes[3]["origin"][0], 0.5);
    assert_eq!(shapes[3]["axis"][2], 2.0);
    assert_eq!(shapes[3]["count"], 2);
    let child = &shapes[3]["shape"];
    assert_eq!(child["positions"][1][0], 0.5);
    assert_eq!(child["normals"][1][2], 1.0);
    assert_eq!(child["texcoords"][1][0], 1.0);
    assert_eq!(child["colors"][1][1], 1.0);
    assert_eq!(child["indices"], mesh["indices"]);
    Session::default().load(scene).unwrap();
}

#[test]
fn sparse_patch_only_converts_replaced_arrays_and_survives_undo_redo() {
    let mut s = Session::default();
    let part = json!({"name":"pins","unit":"mm","shape":{"type":"radial_pattern",
        "axis":[0,1,0],"origin":[50,0,0],"count":3,"shape":{
            "type":"box","size":[10,20,10],"center":[100,0,0]}}});
    run(&mut s, "put", json!({"part":part})).unwrap();
    let before = s.scene();
    run(&mut s, "transaction", json!({"ifRevision":1,"steps":[
        {"op":"edit","args":{"name":"pins","changes":{"unit":"cm","shape":{"shape":{"size":[2,5,2]}}}}},
        {"op":"edit","args":{"name":"pins","changes":{"unit":"in","shape":{"origin":[1,0,0]}}}}
    ]})).unwrap();
    let after = s.scene();
    let result = s.inspect(Some("pins")).unwrap();
    let pattern = &result["source"]["shape"];
    assert_eq!(pattern["origin"][0], 0.0254);
    assert_eq!(pattern["shape"]["center"][0], 0.1);
    assert_eq!(pattern["shape"]["size"], json!([0.02, 0.05, 0.02]));
    run(&mut s, "undo", json!({})).unwrap();
    assert_eq!(s.scene(), before);
    run(&mut s, "redo", json!({})).unwrap();
    assert_eq!(s.scene(), after);
    for changes in [
        json!({"unit":"cm"}),
        json!({"unit":null,"shape":{"origin":[0,0,0]}}),
        json!({"unit":"feet","shape":{"origin":[1,1,1]}}),
        json!({"shape":{"unit":"mm"}}),
        json!({"unit":"cm","shape":{"shape":{"size":[0,2,2]}}}),
    ] {
        assert!(run(&mut s, "edit", json!({"name":"pins","changes":changes})).is_err());
        assert_eq!(s.scene(), after);
        assert_eq!(s.revision, 4);
    }
}

#[test]
fn unit_schema_is_consistent_and_input_remains_strict() {
    let props = &schema()["properties"];
    assert_eq!(props["unit"], props["parts"]["items"]["properties"]["unit"]);
    let decode = |unit: &Value| {
        serde_json::from_value::<Part>(json!({
            "name":"cube","unit":unit,"shape":{"type":"box","size":[1,1,1]}
        }))
    };
    for alias in props["unit"]["enum"].as_array().unwrap() {
        decode(alias).unwrap();
    }
    for bad in [Value::Null, json!("cm2"), json!(3), json!({"mm":null})] {
        assert!(decode(&bad).is_err());
        assert!(serde_json::from_value::<Scene>(
            json!({"version":1,"name":"bad","parts":[],"unit":bad})
        )
        .is_err());
    }
    for invalid in [
        r#"{"version":1,"name":"bad","unit":"mm","parts":[],"unit":"mm"}"#,
        r#"{"version":1,"name":"bad","parts":[{"name":"p","unit":"m","unit":"mm","shape":{"type":"box","size":[1,1,1]}}]}"#,
        r#"{"version":1,"name":"bad","unit":"mm","parts":[["p",null,null,"cm",{"type":"box","size":[1,1,1]}]]}"#,
    ] {
        assert!(serde_json::from_str::<Scene>(invalid).is_err());
    }
}
