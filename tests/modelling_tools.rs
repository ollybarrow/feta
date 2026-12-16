use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn fixture() -> Session {
    let mut s = Session::default();
    s.load(
        serde_json::from_value(json!({
            "version":1, "name":"Parts", "parts":[
                {"name":"base","shape":{"type":"box","size":[4,1,3]}},
                {"name":"cap","shape":{"type":"box","size":[2,1,2],"center":[1,2,0]}},
                {"name":"pin","shape":{"type":"box","size":[1,2,1],"center":[5,1,0]}}
            ]
        }))
        .unwrap(),
    )
    .unwrap();
    s
}

fn edit(op: &str, args: Value) -> Value {
    let mut s = fixture();
    let before = s.scene();
    let revision = s.revision;
    let reply = run(&mut s, op, args).unwrap_or_else(|e| panic!("{op}: {e:?}"));
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, revision);
    let mut check = Session::default();
    check
        .load(serde_json::from_value(reply["scene"].clone()).unwrap())
        .unwrap();
    reply
}

fn part<'a>(reply: &'a Value, name: &str) -> &'a Value {
    reply["scene"]["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap()
}

fn vector(actual: &Value, expected: [f64; 3]) {
    let values: [f64; 3] = serde_json::from_value(actual.clone()).unwrap();
    for (a, b) in values.into_iter().zip(expected) {
        assert!((a - b).abs() < 1e-6, "{values:?} vs {expected:?}");
    }
}

fn center(reply: &Value, name: &str, expected: [f64; 3]) {
    vector(&part(reply, name)["shape"]["center"], expected);
}

#[test]
fn native_transforms_keep_shape_and_group_pivot() {
    let moved = edit(
        "scene_translate",
        json!({"parts":["cap"],"offset":[1,0,-1]}),
    );
    center(&moved, "cap", [2., 2., -1.]);
    center(&moved, "pin", [5., 1., 0.]);
    let scaled = edit(
        "scene_scale",
        json!({"scene":moved["scene"],"factor":2,"pivot":[1,1,0]}),
    );
    center(&scaled, "cap", [3., 3., -2.]);
    vector(&part(&scaled, "base")["shape"]["size"], [8., 2., 6.]);
    let turn = edit(
        "scene_rotate",
        json!({"parts":["base","cap"],"pivot":[0,0,0],"direction":[0,2,0],"degrees":90}),
    );
    vector(&part(&turn, "base")["shape"]["size"], [3., 1., 4.]);
    center(&turn, "cap", [0., 2., -1.]);
    assert_eq!(turn["bakedParts"], json!([]));
    let fit = edit(
        "scene_fit_box",
        json!({"parts":["base"],"size":[8,5,9],"center":[2,1,3]}),
    );
    vector(&part(&fit, "base")["shape"]["size"], [8., 2., 6.]);
    center(&fit, "base", [2., 1., 3.]);
    let resize = edit("scene_resize", json!({"parts":["cap"],"size":[8,5,9]}));
    vector(&part(&resize, "cap")["shape"]["size"], [8., 5., 9.]);
    center(&resize, "cap", [1., 2., 0.]);
}

#[test]
fn reflection_reverses_winding_and_preserves_vertex_attributes() {
    let mesh = json!({"type":"mesh","positions":[[0,0,0],[1,0,0],[0,1,0]],
        "indices":[0,1,2],"normals":[[0,0,1],[0,0,1],[0,0,1]],"texcoords":[[0,0],[1,0],[0,1]]});
    let reply = edit(
        "scene_mirror",
        json!({"scene":{"version":1,"name":"Test","parts":[{"name":"tri","shape":mesh}]},
        "axis":"z","plane":2,"copyPrefix":"other_"}),
    );
    let other = &part(&reply, "other_tri")["shape"];
    vector(&other["positions"][0], [0., 0., 4.]);
    vector(&other["normals"][0], [0., 0., -1.]);
    assert_eq!(other["indices"], json!([0, 2, 1]));
    assert_eq!(
        other["texcoords"],
        part(&reply, "tri")["shape"]["texcoords"]
    );
    let rotated = edit(
        "scene_rotate",
        json!({"parts":["cap"],"direction":[0,0,1],"degrees":45}),
    );
    assert_eq!(rotated["bakedParts"], json!(["cap"]));
    let baked = &part(&rotated, "cap")["shape"];
    assert_eq!(baked["type"], "mesh");
    let s = std::f64::consts::FRAC_1_SQRT_2;
    vector(&baked["normals"][0], [-s, -s, 0.]);
}

#[test]
fn placement_uses_part_or_group_bounds_as_requested() {
    let aligned = edit("scene_align", json!({"axis":"y","at":0,"mark":"min"}));
    center(&aligned, "pin", [5., 1., 0.]);
    center(&aligned, "cap", [1., 0.5, 0.]);
    let placed = edit(
        "scene_place",
        json!({"parts":["base","cap"],"target":[0,0,0],"anchor":[0,0,0]}),
    );
    center(&placed, "base", [2., 0.5, 1.5]);
    center(&placed, "cap", [3., 2.5, 1.5]);
    let mate = edit(
        "scene_mate",
        json!({"parts":["cap"],"reference":"base","axis":"x","side":"min","gap":0.5}),
    );
    center(&mate, "cap", [-3.5, 0., 0.]);
    let drop = edit("scene_drop", json!({"parts":["cap"]}));
    center(&drop, "cap", [1., 1., 0.]);
    let snapped = edit("scene_snap", json!({"spacing":[2,3,1]}));
    center(&snapped, "cap", [2., 3., 0.]);
    let exploded = edit("scene_explode", json!({"pivot":[0,0,0],"factor":3}));
    center(&exploded, "cap", [3., 6., 0.]);
    vector(&part(&exploded, "cap")["shape"]["size"], [2., 1., 2.]);
}

#[test]
fn ordered_arrangements_handle_unequal_sizes() {
    let evenly = edit("scene_distribute", json!({"axis":"x"}));
    center(&evenly, "cap", [2.5, 2., 0.]);
    let stack = edit(
        "scene_stack",
        json!({"parts":["pin","base","cap"],"axis":"y","start":-1,"gap":0.5}),
    );
    center(&stack, "base", [0., 2., 0.]);
    center(&stack, "cap", [1., 3.5, 0.]);
    let pack = edit("scene_pack", json!({"bed":[4,5.5],"gap":0.5}));
    center(&pack, "base", [2., 0.5, 1.5]);
    center(&pack, "cap", [1., 0.5, 4.5]);
    center(&pack, "pin", [3., 1., 4.]);
}

#[test]
fn copies_are_relative_to_original_and_path_is_length_parameterized() {
    let cloned = edit(
        "scene_clone",
        json!({"parts":["cap"],"prefix":"alt_","offset":[0,2,0]}),
    );
    center(&cloned, "alt_cap", [1., 4., 0.]);
    let line = edit(
        "scene_linear_array",
        json!({"parts":["pin"],"count":4,"step":[1,0,3]}),
    );
    center(&line, "pin_4", [8., 1., 9.]);
    let circle = edit(
        "scene_radial_array",
        json!({"parts":["pin"],"count":4,"pivot":[0,0,0],"direction":[0,1,0]}),
    );
    center(&circle, "pin_2", [0., 1., -5.]);
    center(&circle, "pin_4", [0., 1., 5.]);
    let grid = edit(
        "scene_grid_array",
        json!({"parts":["pin"],"rows":2,"columns":3,"rowStep":[1,0,3],"columnStep":[1,0,0]}),
    );
    center(&grid, "pin_6", [8., 1., 3.]);
    let path = edit(
        "scene_path_array",
        json!({"parts":["pin"],"count":4,"points":[[0,0,0],[1,0,0],[1,0,5]]}),
    );
    center(&path, "pin", [0., 0., 0.]);
    center(&path, "pin_2", [1., 0., 1.]);
    center(&path, "pin_4", [1., 0., 5.]);
}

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

#[test]
fn malformed_or_excessive_edits_leave_session_untouched() {
    let mut s = fixture();
    let before = s.scene();
    let revision = s.revision;
    for (op, args) in [
        ("scene_translate", json!({"parts":["bad"],"offset":[0,0,0]})),
        ("scene_translate", json!({"offset":[0,0,1e10]})),
        ("scene_rotate", json!({"direction":[0,0,0],"degrees":45})),
        ("scene_scale", json!({"factor":-1})),
        (
            "scene_mate",
            json!({"parts":["cap"],"reference":"cap","axis":"x","side":"min"}),
        ),
        ("scene_linear_array", json!({"count":512,"step":[1,0,0]})),
        (
            "scene_grid_array",
            json!({"rows":2,"columns":3,"rowStep":[1,0,0],"columnStep":[2,0,0]}),
        ),
        (
            "scene_path_array",
            json!({"count":4,"points":[[1,0,0],[1,0,0]]}),
        ),
        ("scene_pack", json!({"bed":[1,1]})),
        ("scene_rename", json!({"names":{"cap":"pin"}})),
        (
            "scene_join",
            json!({"parts":["base","base"],"name":"joined"}),
        ),
        ("scene_material", json!({"material":{"roughness":1.5}})),
        (
            "scene_gradient",
            json!({"axis":"z","from":"#111111","to":"#222222"}),
        ),
        ("scene_filter", json!({"shape":"sphere"})),
    ] {
        assert!(run(&mut s, op, args).is_err(), "{op}");
        assert_eq!(s.revision, revision);
        assert_eq!(s.scene(), before);
    }
}
