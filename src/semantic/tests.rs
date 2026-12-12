use super::*;
use crate::model::generate;
use serde_json::json;

fn part(name: &str) -> Value {
    json!({"name":name,"shape":{"type":"box","size":[2,1,2]}})
}

fn scene() -> Snapshot {
    serde_json::from_value(json!({"scene":{
        "name":"lamp","version":1,"parts":[part("base"),part("arm.a"),part("arm.b")]
    }}))
    .unwrap()
}

fn grouped(lock: bool) -> Snapshot {
    apply(&scene(), &[
        json!({"op":"group","id":"body","role":"lamp","locked":lock}),
        json!({"op":"group","id":"joints","role":"hinge","members":["arm.*","arm.a"],"parent":"body"}),
        json!({"op":"group","id":"mount","role":"hinge","members":["base","arm.a"]}),
    ]).unwrap()
}

#[test]
fn hierarchy_moves_descendants_once_and_freezes_resolved_members() {
    let s = grouped(false);
    assert_eq!(s.groups["joints"].members, ["arm.a", "arm.b"]);
    let out = apply(
        &s,
        &[
            json!({"op":"put","part":part("arm.c")}),
            json!({"op":"rename","name":"reading lamp"}),
            json!({"op":"paint","select":"@body","color":"#002288"}),
            json!({"op":"transform","select":"role:hinge","offset":[0,1,0]}),
        ],
    )
    .unwrap();
    assert_eq!(out.scene.name, "reading lamp");
    assert_eq!(out.scene.parts[0].color, None);
    assert_eq!(out.scene.parts[2].color.as_deref(), Some("#002288"));
    assert_eq!(out.scene.parts[3].color, None);
    for p in &out.scene.parts[..3] {
        assert_eq!(json!(p.shape)["center"], json!([0., 1., 0.]));
    }
    assert_eq!(select(&out, "arm.*").unwrap().len(), 3);
    assert_eq!(select(&out, "@body").unwrap().len(), 2);
}

#[test]
fn locked_descendants_cannot_be_edited_through_any_alias() {
    let s = grouped(true);
    for op in [
        json!({"op":"put","part":part("arm.b")}),
        json!({"op":"paint","select":"@mount","color":"#ffbbff"}),
        json!({"op":"transform","select":"arm.*","scale":2}),
        json!({"op":"remove","select":"arm.b"}),
    ] {
        let result = apply(&s, &[json!({"op":"ungroup","id":"joints"}), op]);
        assert!(result.unwrap_err().contains("locked"));
    }
    let unlocked = apply(&s, &[json!({"op":"ungroup","id":"joints"})]).unwrap();
    assert!(apply(&unlocked, &[json!({"op":"remove","select":"arm.b"})]).is_ok());
}

#[test]
fn remove_cleans_overlaps_and_preserves_empty_groups() {
    let mut s = grouped(false);
    s.scene
        .parts
        .push(serde_json::from_value(part("@body")).unwrap());
    let out = apply(&s, &[json!({"op":"remove","select":"@body"})]).unwrap();
    validate(&out).unwrap();
    assert_eq!(out.groups["mount"].members, ["base"]);
    assert!(select(&out, "@body").unwrap().is_empty());
    assert!(select(&out, "part:@body").unwrap().contains("@body"));
    assert!(apply(&out, &[json!({"op":"remove","select":"@body"})]).is_err());
}

#[test]
fn graph_and_wire_errors_reject_the_batch() {
    let s = grouped(false);
    for op in [
        json!({"op":"group","id":"body","role":"root","parent":"joints"}),
        json!({"op":"group","id":"x","role":"invalid","parent":"missing"}),
        json!({"op":"group","id":"","role":"root"}),
        json!({"op":"group","id":"x","role":"","members":["base"]}),
        json!({"op":"ungroup","id":"body"}),
        json!({"op":"paint","select":"*","color":"invalid"}),
        json!({"op":"remove","select":"role:missing"}),
        json!({"op":"remove","select":"@typo"}),
        json!({"op":"transform","select":"*","scale":0}),
        json!({"op":"transform","select":"*","rotate":[1,0,0]}),
    ] {
        let ops = [json!({"op":"rename","name":"temporary"}), op];
        assert!(apply(&s, &ops).unwrap_err().contains("operation 2"));
        assert_eq!(s.scene.name, "lamp");
    }
    let mut bad = s.clone();
    bad.groups
        .get_mut("body")
        .unwrap()
        .members
        .push("missing".into());
    assert!(validate(&bad).is_err());
    bad.groups.get_mut("body").unwrap().members = vec!["base".into(); 2];
    assert!(validate(&bad).is_err());
}

#[test]
fn transforms_preserve_each_native_parameterization() {
    let mut s = scene();
    let shapes = [
        json!({"type":"ellipsoid","radii":[2,1,1]}),
        json!({"type":"mesh","positions":[[0,0,0],[2,0,0],[1,2,0]],"indices":[0,1,2]}),
        json!({"type":"loft","rings":[{"center":[0,0,0],"radius":[1,2]},
            {"center":[0,2,0],"radius":[2,3],"twist":0.4}]}),
        json!({"type":"section_loft","sections":[[[0,0,0],[1,0,0],[1,1,0]],
            [[0,0,1],[1,0,1],[1,1,1]]]}),
        json!({"type":"radial_pattern","origin":[1,3,0],"axis":[0,1,0],"count":3,
            "shape":{"type":"radial_pattern","origin":[0,1,0],"axis":[1,0,0],"count":2,
            "shape":{"type":"lathe","origin":[2,0,1],"axis":[0,0,1],"profile":[[1,1],[3,2]]}}}),
    ];
    for (i, shape) in shapes.into_iter().enumerate() {
        let mut p = part(&format!("test.{i}"));
        p["shape"] = shape;
        s.scene.parts.push(serde_json::from_value(p).unwrap());
    }
    let op = json!({"op":"transform","select":"*","pivot":[2,1,0],"scale":2,"offset":[1,3,0]});
    let out = apply(&s, &[op]).unwrap();
    for (a, b) in s.scene.parts.iter().zip(&out.scene.parts) {
        let before = generate(a).unwrap();
        let after = generate(b).unwrap();
        assert_eq!(before.indices, after.indices);
        for ([x, y, z], point) in before.positions.into_iter().zip(after.positions) {
            for (p, q) in [2. * x - 1., 2. * y + 2., 2. * z].into_iter().zip(point) {
                assert!((p - q).abs() < 1e-5, "{} {p} != {q}", a.name);
            }
        }
    }
}
