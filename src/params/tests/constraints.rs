use super::*;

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
