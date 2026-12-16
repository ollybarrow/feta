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

// An open hinge has three identical knuckle lengths. Their coaxial pin
// and both leaves remain separate outputs.
fn hinge(p: &mut Part) {
    p.derive("bore_mm", add("$pin_mm", scale("$clearance_mm", 2.)));
    p.derive(
        "knuckle_mm",
        json!({"$div":[sub("$length_mm",scale("$clearance_mm",2.)),3]}),
    );
    p.derive("step_mm", add("$knuckle_mm", "$clearance_mm"));
    p.derive("setback_mm", add(half("$barrel_mm"), "$clearance_mm"));
    p.less("Pin leaves a barrel wall", "$bore_mm", "$barrel_mm");
    p.less("Leaf fits barrel", "$thickness_mm", "$barrel_mm");
    p.less("Leaf extends beyond knuckle", "$setback_mm", "$reach_mm");
    p.less("Two hinge gaps fit", 0, "$knuckle_mm");
    let leaf = json!([
        sub("$reach_mm", "$setback_mm"),
        "$length_mm",
        "$thickness_mm"
    ]);
    let center = add("$reach_mm", "$setback_mm");
    p.block(
        "left_leaf",
        leaf.clone(),
        json!([scale(center.clone(), -0.5), half("$length_mm"), 0]),
    );
    p.block(
        "right_leaf",
        leaf,
        json!([half(center), half("$length_mm"), 0]),
    );
    for (index, y) in [json!(0), json!("$step_mm"), scale("$step_mm", 2.)]
        .into_iter()
        .enumerate()
    {
        let (leaf, result, side) = match index {
            0 => ("left_leaf", "lower", -0.5),
            1 => ("right_leaf", "right_blank", 0.5),
            _ => ("lower", "left_blank", -0.5),
        };
        let barrel = format!("barrel_{index}");
        let tab = format!("tab_{index}");
        let knuckle = format!("knuckle_{index}");
        p.cylinder(&barrel, "$barrel_mm", y.clone(), "$knuckle_mm");
        p.block(
            &tab,
            json!(["$setback_mm", "$knuckle_mm", "$thickness_mm"]),
            json!([scale("$setback_mm", side), add(y, half("$knuckle_mm")), 0]),
        );
        p.join(&knuckle, &tab, &barrel);
        p.join(result, leaf, &knuckle);
    }
    p.hole("left", "left_blank", "y", json!([0, 0, 0]), "$bore_mm");
    p.hole("right", "right_blank", "y", json!([0, 0, 0]), "$bore_mm");
    p.cylinder("pin", "$pin_mm", 0, "$length_mm");
    p.outputs = vec!["left".into(), "right".into(), "pin".into()];
}

pub(super) const PARTS: &[Recipe] = &[
    Recipe {
        name: "make_angle_bracket",
        description: "Right angle bracket with one centred hole in each free leg. Width and \
                      height include stock thickness.",
        inputs: &[
            ("width_mm", 40.),
            ("height_mm", 32.),
            ("depth_mm", 20.),
            ("thickness_mm", 3.),
            ("hole_mm", 5.),
        ],
        build: |p| {
            p.derive("free_width_mm", sub("$width_mm", "$thickness_mm"));
            p.derive("free_height_mm", sub("$height_mm", "$thickness_mm"));
            p.less("Base hole clears wall", "$hole_mm", "$free_width_mm");
            p.less("Side hole clears base", "$hole_mm", "$free_height_mm");
            p.less("Holes clear ends", "$hole_mm", "$depth_mm");
            p.block(
                "foot",
                json!(["$width_mm", "$thickness_mm", "$depth_mm"]),
                json!([half("$width_mm"), half("$thickness_mm"), 0]),
            );
            p.block(
                "back",
                json!(["$thickness_mm", "$free_height_mm", "$depth_mm"]),
                json!([
                    half("$thickness_mm"),
                    half(add("$height_mm", "$thickness_mm")),
                    0
                ]),
            );
            p.join("blank", "foot", "back");
            p.hole(
                "base",
                "blank",
                "y",
                json!([half(add("$width_mm", "$thickness_mm")), 0, 0]),
                "$hole_mm",
            );
            p.hole(
                "bracket",
                "base",
                "x",
                json!([0, half(add("$height_mm", "$thickness_mm")), 0]),
                "$hole_mm",
            );
        },
    },
    Recipe {
        name: "make_clevis_bracket",
        description: "Forked pivot mount with a transverse pin bore and centred base fixing. \
                      Ear height excludes base.",
        inputs: &[
            ("gap_mm", 16.),
            ("ear_mm", 5.),
            ("ear_height_mm", 24.),
            ("base_mm", 5.),
            ("depth_mm", 18.),
            ("pin_mm", 8.),
            ("fixing_mm", 6.),
        ],
        build: |p| {
            p.less("Pin clears base and tops", "$pin_mm", "$ear_height_mm");
            p.less("Pin clears ends", "$pin_mm", "$depth_mm");
            p.less("Base fixing fits gap", "$fixing_mm", "$gap_mm");
            p.less("Base fixing clears ends", "$fixing_mm", "$depth_mm");
            p.derive("width_mm", add("$gap_mm", scale("$ear_mm", 2.)));
            p.derive("axis_height_mm", add("$base_mm", half("$ear_height_mm")));
            p.block(
                "base",
                json!(["$width_mm", "$base_mm", "$depth_mm"]),
                json!([0, half("$base_mm"), 0]),
            );
            p.block(
                "ear",
                json!(["$ear_mm", "$ear_height_mm", "$depth_mm"]),
                json!([scale(add("$gap_mm", "$ear_mm"), -0.5), "$axis_height_mm", 0]),
            );
            p.feature(json!({"id":"ears","op":"linear_pattern","target":"ear","count":2,"step_mm":[add("$gap_mm","$ear_mm"),0,0]}));
            p.join("fork", "base", "ears");
            p.hole(
                "pivot",
                "fork",
                "x",
                json!([0, "$axis_height_mm", 0]),
                "$pin_mm",
            );
            p.hole("clevis", "pivot", "y", json!([0, 0, 0]), "$fixing_mm");
        },
    },
    Recipe {
        name: "make_shelf_bracket",
        description: "Gusseted shelf support with a central triangular web between horizontal \
                      flange and vertical back.",
        inputs: &[
            ("reach_mm", 120.),
            ("drop_mm", 90.),
            ("width_mm", 30.),
            ("thickness_mm", 4.),
            ("web_mm", 5.),
        ],
        build: |p| {
            p.less("Flange extends past back", "$thickness_mm", "$reach_mm");
            p.less("Back extends below flange", "$thickness_mm", "$drop_mm");
            p.less("Web narrower than flange", "$web_mm", "$width_mm");
            p.derive("web_height_mm", sub("$drop_mm", "$thickness_mm"));
            p.block(
                "back",
                json!(["$thickness_mm", "$web_height_mm", "$width_mm"]),
                json!([half("$thickness_mm"), half("$web_height_mm"), 0]),
            );
            p.block(
                "flange",
                json!(["$reach_mm", "$thickness_mm", "$width_mm"]),
                json!([half("$reach_mm"), sub("$drop_mm", half("$thickness_mm")), 0]),
            );
            p.join("angle", "back", "flange");
            p.feature(json!({"id":"triangle","op":"sketch","plane":"xy","origin_mm":[0,0,scale("$web_mm",-0.5)],
                "profile":{"type":"polygon","points_mm":[["$thickness_mm",0],["$reach_mm","$web_height_mm"],["$thickness_mm","$web_height_mm"]]}}));
            p.feature(
                json!({"id":"rib","op":"extrude","sketch":"triangle","distance_mm":"$web_mm"}),
            );
            p.join("support", "angle", "rib");
        },
    },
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
    Recipe {
        name: "make_hinge",
        description: "Open three-knuckle butt hinge with separate leaves and pin. Reach is pin \
                      axis to leaf edge. Clearance sets axial gaps and radial pin play.",
        inputs: &[
            ("length_mm", 60.),
            ("reach_mm", 22.),
            ("thickness_mm", 2.),
            ("barrel_mm", 8.),
            ("pin_mm", 4.),
            ("clearance_mm", 0.2),
        ],
        build: hinge,
    },
    Recipe {
        name: "make_mounting_rail",
        description: "Rectangular rail with a linear row of counterbored holes. Margin is end \
                      to hole centre.",
        inputs: &[
            ("width_mm", 18.),
            ("height_mm", 10.),
            ("margin_mm", 12.),
            ("pitch_mm", 35.),
            ("count", 5.),
            ("bore_mm", 5.5),
            ("seat_mm", 9.),
            ("seat_depth_mm", 5.),
        ],
        build: |p| {
            p.less("Counterbore wider than hole", "$bore_mm", "$seat_mm");
            p.less("Counterbore leaves floor", "$seat_depth_mm", "$height_mm");
            p.less("Seats clear sides", "$seat_mm", "$width_mm");
            p.less("Seats clear ends", half("$seat_mm"), "$margin_mm");
            p.less("Seats do not intersect", "$seat_mm", "$pitch_mm");
            p.derive(
                "length_mm",
                add(
                    scale("$margin_mm", 2.),
                    json!({"$mul":["$pitch_mm",sub("$count",1)]}),
                ),
            );
            p.derive("floor_mm", sub("$height_mm", "$seat_depth_mm"));
            p.block(
                "bar",
                json!(["$width_mm", "$height_mm", "$length_mm"]),
                json!([0, half("$height_mm"), sub(half("$length_mm"), "$margin_mm")]),
            );
            p.turn(
                "drill",
                json!([
                    [0, 0],
                    [half("$bore_mm"), 0],
                    [half("$bore_mm"), "$floor_mm"],
                    [half("$seat_mm"), "$floor_mm"],
                    [half("$seat_mm"), "$height_mm"],
                    [0, "$height_mm"]
                ]),
            );
            p.feature(json!({"id":"row","op":"linear_pattern","target":"drill","count":"$count","step_mm":[0,0,"$pitch_mm"]}));
            p.cut("rail", "bar", "row");
        },
    },
];
