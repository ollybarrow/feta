use super::*;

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
];
