use super::*;

// X spans the feet, Y runs up the body and Z follows the supported shaft.
fn bearing_block(p: &mut Part) {
    p.less(
        "Fixings clear central bore",
        add("$bore_mm", "$fixing_mm"),
        "$pitch_mm",
    );
    p.less(
        "Fixings clear sides",
        add("$pitch_mm", "$fixing_mm"),
        "$width_mm",
    );
    p.less("Fixings clear ends", "$fixing_mm", "$depth_mm");
    p.derive(
        "side_margin_mm",
        half(sub("$width_mm", add("$pitch_mm", "$fixing_mm"))),
    );
    p.block(
        "blank",
        json!(["$width_mm", "$height_mm", "$depth_mm"]),
        json!([0, half("$height_mm"), 0]),
    );
    p.hole(
        "bored",
        "blank",
        "z",
        json!([0, "$axis_height_mm", 0]),
        "$bore_mm",
    );
    p.hole(
        "left",
        "bored",
        "y",
        json!([scale("$pitch_mm", -0.5), 0, 0]),
        "$fixing_mm",
    );
    p.hole(
        "block",
        "left",
        "y",
        json!([half("$pitch_mm"), 0, 0]),
        "$fixing_mm",
    );
}

pub(super) const PARTS: &[Recipe] = &[
    Recipe {
        name: "make_pillow_block",
        description: "Solid rectangular bearing housing with shaft bore at specified axis \
                      height and two vertical mounting holes.",
        inputs: &[
            ("width_mm", 68.),
            ("height_mm", 38.),
            ("depth_mm", 24.),
            ("axis_height_mm", 22.),
            ("bore_mm", 20.),
            ("pitch_mm", 50.),
            ("fixing_mm", 7.),
        ],
        build: |p| {
            p.less("Bore clears bottom", half("$bore_mm"), "$axis_height_mm");
            p.less(
                "Bore clears top",
                add("$axis_height_mm", half("$bore_mm")),
                "$height_mm",
            );
            bearing_block(p);
        },
    },
    Recipe {
        name: "make_split_clamp",
        description: "Two-piece shaft clamp with a horizontal relief gap, through bolts and \
                      two removable halves. Height includes gap.",
        inputs: &[
            ("width_mm", 54.),
            ("height_mm", 26.),
            ("depth_mm", 16.),
            ("bore_mm", 14.),
            ("gap_mm", 1.),
            ("pitch_mm", 36.),
            ("fixing_mm", 5.),
        ],
        build: |p| {
            p.less("Bore leaves outer walls", "$bore_mm", "$height_mm");
            p.less("Split crosses bore", "$gap_mm", "$bore_mm");
            p.derive("axis_height_mm", half("$height_mm"));
            p.derive("jaw_height_mm", half(sub("$height_mm", "$gap_mm")));
            bearing_block(p);
            let size = json!(["$width_mm", "$jaw_height_mm", "$depth_mm"]);
            for (id, y) in [
                ("base", half("$jaw_height_mm")),
                ("cap", sub("$height_mm", half("$jaw_height_mm"))),
            ] {
                let mask = format!("{id}_mask");
                p.block(&mask, size.clone(), json!([0, y, 0]));
                p.feature(json!({"id":id,"op":"intersect","target":"block","tool":mask}));
                p.outputs.push(id.into());
            }
        },
    },
    Recipe {
        name: "make_slotted_base",
        description: "Adjustable base plate with two parallel round-ended slots. Travel is the \
                      distance between end centres. Pitch crosses the width.",
        inputs: &[
            ("length_mm", 64.),
            ("width_mm", 40.),
            ("thickness_mm", 5.),
            ("travel_mm", 32.),
            ("slot_mm", 6.),
            ("pitch_mm", 24.),
        ],
        build: |p| {
            p.derive("slot_length_mm", add("$travel_mm", "$slot_mm"));
            p.less("Slots clear ends", "$slot_length_mm", "$length_mm");
            p.less(
                "Slots clear sides",
                add("$pitch_mm", "$slot_mm"),
                "$width_mm",
            );
            p.less("Slots stay separate", "$slot_mm", "$pitch_mm");
            p.block(
                "base",
                json!(["$length_mm", "$thickness_mm", "$width_mm"]),
                json!([0, half("$thickness_mm"), 0]),
            );
            let z = scale("$pitch_mm", -0.5);
            p.block(
                "bridge",
                json!(["$travel_mm", "$thickness_mm", "$slot_mm"]),
                json!([0, half("$thickness_mm"), z]),
            );
            p.feature(json!({"id":"end","op":"cylinder","axis":"y","origin_mm":[scale("$travel_mm",-0.5),0,z],
                "radius_mm":half("$slot_mm"),"height_mm":"$thickness_mm"}));
            p.feature(json!({"id":"ends","op":"linear_pattern","target":"end","count":2,"step_mm":["$travel_mm",0,0]}));
            p.join("slot", "bridge", "ends");
            p.feature(json!({"id":"slots","op":"linear_pattern","target":"slot","count":2,"step_mm":[0,0,"$pitch_mm"]}));
            p.cut("plate", "base", "slots");
        },
    },
];
