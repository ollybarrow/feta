use super::{center, edit, part, vector};
use serde_json::json;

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
