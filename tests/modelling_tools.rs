#[path = "modelling_tools/clearance.rs"]
mod clearance;
#[path = "modelling_tools/cross_laps.rs"]
mod cross_laps;
#[path = "modelling_tools/dado_export.rs"]
mod dado_export;
#[path = "modelling_tools/dados.rs"]
mod dados;
#[path = "modelling_tools/distribution.rs"]
mod distribution;
#[path = "modelling_tools/extension.rs"]
mod extension;
#[path = "modelling_tools/fasteners.rs"]
mod fasteners;
#[path = "modelling_tools/fit_opening.rs"]
mod fit_opening;
#[path = "modelling_tools/fit_pockets.rs"]
mod fit_pockets;
#[path = "modelling_tools/geared_rocker.rs"]
mod geared_rocker;
#[path = "modelling_tools/gears.rs"]
mod gears;
#[path = "modelling_tools/hatch.rs"]
mod hatch;
#[path = "modelling_tools/keyholes.rs"]
mod keyholes;
#[path = "modelling_tools/linkage.rs"]
mod linkage;
#[path = "modelling_tools/linkage_cycle.rs"]
mod linkage_cycle;
#[path = "modelling_tools/parts.rs"]
mod parts;
#[path = "modelling_tools/placement.rs"]
mod placement;
#[path = "modelling_tools/recess.rs"]
mod recess;
#[path = "modelling_tools/shelf_pins.rs"]
mod shelf_pins;
#[path = "modelling_tools/split.rs"]
mod split;
#[path = "modelling_tools/split_layout.rs"]
mod split_layout;
#[path = "modelling_tools/thicken.rs"]
mod thicken;
#[path = "modelling_tools/transfer_holes.rs"]
mod transfer_holes;
#[path = "modelling_tools/vents.rs"]
mod vents;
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
    let parts = reply["scene"]["parts"].as_array().unwrap();
    parts.iter().find(|p| p["name"] == name).unwrap()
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
