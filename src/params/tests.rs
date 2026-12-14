use super::*;
use crate::{
    model::generate,
    project::{self, Snapshot},
    semantic,
};
use serde_json::json;

fn source() -> Snapshot {
    serde_json::from_value(json!({"scene":{"version":1,"name":"stand","parts":[
        {"name":"post","shape":{"type":"box","center":[0,0.5,0],"size":[0.1,1,0.1]}},
        {"name":"top","shape":{"type":"box","center":[0,1.05,0],"size":[0.4,0.1,0.4]}}
    ]}}))
    .unwrap()
}

#[test]
fn a_single_input_drives_shapes_and_motion_without_mutating_the_source() {
    let base = source();
    let plan = json!({
        "parameters":{"half":{"$div":["$height",2]},"height":1,"rise":{"$sub":["$height",1]}},
        "dimensions":[
            {"part":"post","path":"/shape/size/1","value":"$height"},
            {"part":"post","path":"/shape/center/1","value":"$half"}
        ],
        "edits":[{"op":"transform","select":"top","offset":[0,"$rise",0]}],
        "joints":[{"pivot":[0,"$height",0],"keys":[[0,0],[2,{"$neg":["$rise"]}]]}]
    });
    for height in [1.25, 2., 0.75] {
        let (resolved, values) =
            resolve(&plan, &Values::from([("height".into(), height)])).unwrap();
        assert!(resolved.get("parameters").is_none());
        assert_eq!(values["half"], height / 2.);
        assert_eq!(
            resolved["joints"][0]["keys"][1][1].as_f64(),
            Some(1. - height)
        );
        assert_eq!(resolved["joints"][0]["pivot"][1].as_f64(), Some(height));
        let out = apply(&base, &resolved).unwrap();
        project::validate(&out).unwrap();
        for (i, part) in out.scene.parts.iter().enumerate() {
            let mesh = generate(part).unwrap();
            let ys = mesh.positions.iter().map(|v| v[1]);
            let y = if i == 0 {
                ys.fold(f32::MIN, f32::max)
            } else {
                ys.fold(f32::MAX, f32::min)
            };
            assert_eq!(y, height as f32);
        }
    }
    assert_eq!(base, source());
}

#[test]
fn locked_descendants_and_invalid_paths_cannot_be_changed() {
    let base = source();
    let locked = semantic::apply(
        &base,
        &[
            json!({"op":"group","id":"body","role":"structure","locked":true}),
            json!({"op":"group","id":"posts","parent":"body","role":"support","members":["post"]}),
        ],
    )
    .unwrap();
    let dim = json!({"part":"post","path":"/shape/size/1","value":2});
    assert!(apply(&locked, &json!({"dimensions":[dim]}))
        .unwrap_err()
        .contains("locked"));
    for bad in [
        json!({"dimensions":[dim,dim]}),
        json!({"dimensions":[{"part":"post","path":"/name","value":2}]}),
        json!({"dimensions":[{"part":"post","path":"/shape/size/3","value":2}]}),
        json!({"dimensions":[{"part":"*","path":"/shape/size/1","value":2}]}),
        json!({"dimensions":[{"part":"post","path":"/shape/size/1","value":0}]}),
        json!({"dimensions":[{"part":"post","path":"/shape/size/1","value":true}]}),
        json!({"dimensions":[dim],"edits":[{"op":"remove","select":"missing"}]}),
        json!({"dimensions":null}),
        json!({"edits":false}),
    ] {
        assert!(apply(&base, &bad).is_err(), "{bad}");
    }
    assert_eq!(base, source());
}

#[test]
fn resolves_nested_math_with_integer_count_and_literal_name() {
    let spec = json!({
        "parameters":{"angle":{"$rad":[30]},"run":{"$hypot":[3,4]}},
        "segments":{"$mul":[4,"$run"]},
        "name":"$$part",
        "x":{"$add":[{"$sin":["$angle"]},{"$clamp":[8,0,4]}]},
        "heading":{"$deg":[{"$atan2":[1,1]}]}
    });
    let (plan, _) = resolve(&spec, &Values::new()).unwrap();
    assert_eq!(plan["segments"].as_u64(), Some(20));
    assert_eq!(plan["name"], "$part");
    assert_eq!(plan["x"], 4.5);
    assert!((plan["heading"].as_f64().unwrap() - 45.).abs() < 1e-10);
}

#[test]
fn rejects_bad_dependencies_and_arithmetic() {
    for bad in [
        json!({"parameters":{"a":"$b","b":{"$mul":["$a",2]}}}),
        json!({"parameters":{"unused":"$missing"}}),
        json!({"parameters":{"9bad":0}}),
        json!({"parameters":null}),
        json!({"value":"$missing"}),
        json!({"value":{"$add":[1],"typo":true}}),
        json!({"value":{"$mul":[1e308,10]}}),
        json!({"value":{"$sqrt":[-1]}}),
        json!({"value":{"$clamp":[7,1,0]}}),
        json!({"value":{"$div":[3,0]}}),
        json!({"value":{"$unknown":[3]}}),
        json!({"value":{"$sub":[3]}}),
        json!({"value":{"$abs":3}}),
    ] {
        assert!(resolve(&bad, &Values::new()).is_err(), "{bad}");
    }
    let spec = json!({"parameters":{"a":1,"b":"$a"}});
    for (key, val) in [
        ("a", f64::NAN),
        ("a", f64::INFINITY),
        ("b", 2.),
        ("typo", 0.),
    ] {
        assert!(resolve(&spec, &Values::from([(key.to_owned(), val)])).is_err());
    }
    let mut chain = json!({"parameters":{}});
    for i in 0..90 {
        chain["parameters"][format!("p{i:02}")] = json!(format!("$p{:02}", i + 1));
    }
    assert!(resolve(&chain, &Values::new())
        .unwrap_err()
        .contains("too deep"));
}

#[test]
fn constraints_apply_after_edits_in_dependency_order_and_rebuild_from_source() {
    let base = source();
    let mut plan = json!({
        "parameters":{"height":1,"gap":0.05,"padding":{"$mul":[2,"$gap"]}},
        "dimensions":[{"part":"post","path":"/shape/size/1","value":"$height"}],
        "edits":[
            {"op":"transform","select":"post","offset":[0.5,0.5,0]},
            {"op":"put","part":{"name":"cap","shape":{"type":"box","size":[1,1,1]}}}
        ],
        "constraints":[
            {"type":"align","target":"cap","reference":"top","axis":"y","anchor":"min","reference_anchor":"max"},
            {"type":"match_size","target":"cap","reference":"top","axis":"z","reference_axis":"x","offset":"$padding"},
            {"type":"align","target":"top","reference":"post","axis":"y","anchor":"min","reference_anchor":"max","offset":"$gap"},
            {"type":"align","target":"top","reference":"post","axis":"x"},
            {"type":"match_size","target":"top","reference":"post","axis":"x","reference_axis":"y","factor":0.5},
            {"type":"match_size","target":"top","reference":"post","axis":"y","factor":0.25}
        ]
    });
    for height in [2., 0.5] {
        let inputs = Values::from([("height".into(), height)]);
        let (out, _) = variant(&base, &plan, &inputs).unwrap();
        let parts = &out.scene.parts;
        let crate::model::Shape::Box { center, size } = parts[1].shape else {
            panic!()
        };
        assert_eq!(center[0], 0.5);
        assert!((center[1] - (1.05 + 0.625 * height)).abs() < 1e-6);
        assert!((size[0] - 0.5 * height).abs() < 1e-6);
        assert!((size[1] - 0.25 * height).abs() < 1e-6);
        assert_eq!(size[2], 0.4);
        let crate::model::Shape::Box { center, size } = parts[2].shape else {
            panic!()
        };
        assert!((center[1] - (1.55 + 0.75 * height)).abs() < 1e-6);
        assert!((size[2] - (0.5 * height + 0.1)).abs() < 1e-6);
        plan["constraints"].as_array_mut().unwrap().reverse();
        assert_eq!(out, variant(&base, &plan, &inputs).unwrap().0);
    }
    assert_eq!(base, source());
}

#[test]
fn constraints_respect_locks_even_if_the_group_is_removed_in_the_batch() {
    let protected = semantic::apply(
        &source(),
        &[
            json!({"op":"group","id":"body","role":"frame","locked":true}),
            json!({"op":"group","id":"posts","role":"support","parent":"body","members":["post"]}),
        ],
    )
    .unwrap();
    let move_top = json!({"type":"align","target":"top","reference":"post","axis":"y"});
    let move_post = json!({"type":"align","target":"post","reference":"top","axis":"y"});
    assert!(apply(&protected, &json!({"constraints":[move_top]})).is_ok());
    let err = apply(
        &protected,
        &json!({
            "edits":[{"op":"ungroup","id":"posts"}],"constraints":[move_post]
        }),
    )
    .unwrap_err();
    assert!(err.contains("locked"), "{err}");
}

#[test]
fn rejects_cyclic_conflicting_and_invalid_constraints() {
    let base = source();
    let align = json!({"type":"align","target":"top","reference":"post","axis":"x"});
    let size = json!({"type":"match_size","target":"top","reference":"post","axis":"x"});
    for constraints in [
        json!(null),
        json!([42]),
        json!([align, align]),
        json!([size, size]),
        json!([size,{"type":"match_size","target":"top","reference":"post","axis":"y","uniform":true}]),
        json!([align,{"type":"align","target":"post","reference":"top","axis":"z"}]),
        json!([{"type":"align","target":"top","reference":"top","axis":"z"}]),
        json!([{"type":"align","target":"*","reference":"top","axis":"z"}]),
        json!([{"type":"align","target":"post","reference":"missing","axis":"z"}]),
        json!([{"type":"align","target":"post","reference":"top","axis":"v"}]),
        json!([{"type":"align","target":"post","reference":"top","axis":"x","reference_anchor":null}]),
        json!([{"type":"align","target":"post","reference":"top","axis":"z","factor":2}]),
        json!([{"type":"match_size","target":"post","reference":"top","axis":"z","offset":-1}]),
        json!([{"type":"match_size","target":"post","reference":"top","axis":"z","factor":-1,"offset":10}]),
        json!([{"type":"align","target":"post","reference":"top","axis":"z","offset":1e15}]),
    ] {
        assert!(
            apply(&base, &json!({"constraints":constraints})).is_err(),
            "{constraints}"
        );
    }
    assert_eq!(base, source());
}

#[test]
fn uniform_size_can_preserve_a_native_lathe() {
    let mut plan = json!({
        "edits":[{"op":"put","part":{"name":"pin","shape":{"type":"lathe",
            "axis":[0,1,0],"profile":[[-1,0.1],[1,0.1]]}}}],
        "constraints":[{"type":"match_size","target":"pin","reference":"post","axis":"y"}]
    });
    assert!(apply(&source(), &plan).unwrap_err().contains("uniform"));
    plan["constraints"][0]["uniform"] = json!(true);
    let out = variant(&source(), &plan, &Values::new()).unwrap().0;
    let crate::model::Shape::Lathe(pin) = &out.scene.parts[2].shape else {
        panic!()
    };
    assert_eq!(pin.profile, [[-0.5, 0.05], [0.5, 0.05]]);
}
