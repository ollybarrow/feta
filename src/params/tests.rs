mod constraints;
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
