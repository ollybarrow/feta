use super::*;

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
