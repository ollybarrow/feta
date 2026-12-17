use super::{center, edit, fixture, part, vector};
use serde_json::json;

#[test]
fn split_merge_filter_and_swap_keep_named_parts_editable() {
    let split = edit("scene_extract", json!({"parts":["pin"],"name":"pins"}));
    assert_eq!(split["remainder"]["parts"].as_array().unwrap().len(), 2);
    let merged = edit(
        "scene_merge",
        json!({"scene":split["remainder"],"other":split["scene"],"prefix":"x_","offset":[3,0,0]}),
    );
    center(&merged, "x_pin", [8., 1., 0.]);
    let swapped = edit("scene_rename", json!({"names":{"base":"cap","cap":"base"}}));
    center(&swapped, "base", [1., 2., 0.]);
    let reordered = edit("scene_reorder", json!({"parts":["pin"]}));
    assert_eq!(reordered["scene"]["parts"][1]["name"], "base");
    let filtered = edit(
        "scene_filter",
        json!({"shape":"box","minSpan":3,"contains":"a"}),
    );
    assert_eq!(filtered["scene"]["parts"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["scene"]["parts"][0]["name"], "base");
    let duplicates = edit("scene_clone", json!({"prefix":"copy_"}));
    let reduced = edit("scene_deduplicate", json!({"scene":duplicates["scene"]}));
    assert_eq!(reduced["scene"], json!(fixture().scene()));
}

#[test]
fn mesh_conversion_join_and_envelope_have_expected_geometry() {
    let baked = edit("scene_bake", json!({"parts":["cap"]}));
    assert_eq!(
        part(&baked, "cap")["shape"]["positions"]
            .as_array()
            .unwrap()
            .len(),
        24
    );
    let joined = edit("scene_join", json!({"parts":["cap","base"],"name":"body"}));
    let mesh = &part(&joined, "body")["shape"];
    assert_eq!(mesh["positions"].as_array().unwrap().len(), 48);
    assert_eq!(mesh["indices"].as_array().unwrap().len(), 72);
    assert_eq!(mesh["indices"][36], 24);
    let envelope = edit("scene_envelope", json!({"name":"wrap","padding":0.5}));
    vector(&part(&envelope, "wrap")["shape"]["size"], [8.5, 4., 4.]);
    center(&envelope, "wrap", [1.75, 1., 0.]);
}

#[test]
fn materials_are_authored_values_and_can_be_reused() {
    let finish = edit(
        "scene_material",
        json!({"parts":["cap"],"material":{"metallic":0.75,"roughness":0.25},"color":"#112233"}),
    );
    let same = edit(
        "scene_transfer_finish",
        json!({"scene":finish["scene"],"parts":["pin"],"reference":"cap"}),
    );
    assert_eq!(part(&same, "pin")["material"]["metallic"], 0.75);
    assert_eq!(part(&same, "pin")["color"], "#112233");
    let gradient = edit(
        "scene_gradient",
        json!({"axis":"x","from":"#000000","to":"#FFFFFF"}),
    );
    assert_eq!(part(&gradient, "cap")["color"], "#333333");
    assert_eq!(part(&gradient, "pin")["color"], "#FFFFFF");
}
