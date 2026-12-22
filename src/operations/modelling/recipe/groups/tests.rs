use super::*;

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn parse(value: Value) -> Step {
    serde_json::from_value(value).unwrap()
}

#[test]
fn explicit_order_and_generated_names_are_stable() {
    let before = names(&["a", "b", "c"]);
    let after = names(&["a", "b", "c", "c_2", "a_2"]);
    for (mode, expected) in [
        ("result", json!(["c", "a", "c_2", "a_2"])),
        ("added", json!(["c_2", "a_2"])),
    ] {
        let mut groups = Groups::default();
        let mut array = parse(json!({"op":"scene_linear_array","args":{
            "parts":["c","a"],"count":2,"step":[1,0,0]},
            "capture":mode,"saveAs":"pattern"}));
        groups.expand(&mut array).unwrap();
        let info = groups.record(&array, &before, &after).unwrap();
        assert_eq!(
            info,
            json!({"added":["c_2","a_2"],"removed":[],"saveAs":"pattern"})
        );
        let mut next =
            parse(json!({"op":"scene_translate","args":{"offset":[1,0,0]},"use":"pattern"}));
        groups.expand(&mut next).unwrap();
        assert_eq!(next.args["parts"], expected);
        assert!(groups.expand(&mut array).is_err());
    }
}

#[test]
fn swaps_and_joins_retire_every_affected_group_even_if_names_survive() {
    let before = names(&["a", "b", "c"]);
    for (op, args, after) in [
        (
            "scene_rename",
            json!({"names":{"a":"b","b":"a"}}),
            names(&["b", "a", "c"]),
        ),
        (
            "scene_join",
            json!({"parts":["a","b"],"name":"a"}),
            names(&["a", "c"]),
        ),
        (
            "scene_extract",
            json!({"parts":["b","c"],"name":"subset"}),
            names(&["b", "c"]),
        ),
    ] {
        let mut groups = Groups::default();
        let mut original =
            parse(json!({"op":"scene_bake","args":{"parts":["a","c"]},"saveAs":"pair"}));
        groups.record(&original, &before, &before).unwrap();
        let safe = parse(json!({"op":"scene_bake","args":{"parts":["c"]},"saveAs":"safe"}));
        groups.record(&safe, &before, &before).unwrap();
        groups
            .record(&parse(json!({"op":op,"args":args})), &before, &after)
            .unwrap();
        assert_eq!(groups.selections(), json!({"safe":["c"]}));
        // Reintroducing a consumed name does not revive the original group.
        let merge = parse(json!({"op":"scene_merge","args":{},"saveAs":"fresh"}));
        groups.record(&merge, &after, &before).unwrap();
        assert_eq!(groups.selections()["fresh"], json!(before));
        let mut stale = parse(json!({"op":"scene_bake","args":{},"use":"pair"}));
        assert!(groups.expand(&mut stale).is_err());
        assert!(groups.expand(&mut original).is_err());
    }
}

#[test]
fn invalid_or_empty_captures_never_select_everything() {
    let mut groups = Groups::default();
    let parts = names(&["a"]);
    let mut valid = parse(json!({"op":"scene_bake","args":{},"saveAs":"all"}));
    groups.record(&valid, &parts, &parts).unwrap();
    for mut step in [
        json!({"capture":"added"}),
        json!({"saveAs":"new","capture":"lost"}),
        json!({"saveAs":" "}),
        json!({"use":"unknown"}),
    ] {
        step["op"] = json!("scene_bake");
        step["args"] = json!({});
        assert!(groups.expand(&mut parse(step)).is_err());
    }
    let mut conflict = parse(json!({"op":"scene_bake","args":{"parts":["a"]},"use":"all"}));
    assert!(groups.expand(&mut conflict).is_err());
    valid.save_as = Some("new".into());
    valid.capture = Some("added".into());
    assert!(groups.record(&valid, &parts, &parts).is_err());
    assert_eq!(groups.selections(), json!({"all":["a"]}));
}
