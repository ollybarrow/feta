use super::*;

pub(super) const PARTS: &[Recipe] = &[
    Recipe {
        name: "make_clevis_pin",
        description: "Headed pin with a cross-drilled retaining hole. Offset is from free end \
                      to hole centre.",
        inputs: &[
            ("diameter_mm", 8.),
            ("length_mm", 30.),
            ("head_mm", 12.),
            ("head_height_mm", 3.),
            ("cross_hole_mm", 2.),
            ("offset_mm", 4.),
        ],
        build: |p| {
            p.less("Head overhangs pin", "$diameter_mm", "$head_mm");
            p.less(
                "Cross hole leaves side walls",
                "$cross_hole_mm",
                "$diameter_mm",
            );
            p.less("Hole clears end", half("$cross_hole_mm"), "$offset_mm");
            p.derive(
                "grip_mm",
                sub("$length_mm", add("$offset_mm", half("$cross_hole_mm"))),
            );
            p.less("Hole clears head", 0, "$grip_mm");
            p.cylinder("pin", "$diameter_mm", 0, "$length_mm");
            p.cylinder("head", "$head_mm", "$length_mm", "$head_height_mm");
            p.join("blank", "pin", "head");
            p.hole(
                "clevis_pin",
                "blank",
                "x",
                json!([0, "$offset_mm", 0]),
                "$cross_hole_mm",
            );
        },
    },
    Recipe {
        name: "make_tubular_rivet",
        description: "Unformed semi-tubular rivet with a flat head and hollow tail. Length \
                      excludes head.",
        inputs: &[
            ("shank_mm", 4.),
            ("length_mm", 12.),
            ("head_mm", 8.),
            ("head_height_mm", 1.2),
            ("tail_bore_mm", 2.5),
            ("tail_depth_mm", 4.),
        ],
        build: |p| {
            p.less("Head overhangs body", "$shank_mm", "$head_mm");
            p.less("Tail remains tubular", "$tail_bore_mm", "$shank_mm");
            p.less("Solid shank remains", "$tail_depth_mm", "$length_mm");
            p.derive("tail_wall_mm", half(sub("$shank_mm", "$tail_bore_mm")));
            p.derive("overall_mm", add("$length_mm", "$head_height_mm"));
            p.turn(
                "rivet",
                json!([
                    [half("$tail_bore_mm"), 0],
                    [half("$shank_mm"), 0],
                    [half("$shank_mm"), "$length_mm"],
                    [half("$head_mm"), "$length_mm"],
                    [half("$head_mm"), "$overall_mm"],
                    [0, "$overall_mm"],
                    [0, "$tail_depth_mm"],
                    [half("$tail_bore_mm"), "$tail_depth_mm"]
                ]),
            );
        },
    },
    Recipe {
        name: "make_t_slot_nut",
        description: "Sliding T-slot nut with a centred fixing bore. The tongue rises above \
                      the base.",
        inputs: &[
            ("width_mm", 16.),
            ("length_mm", 22.),
            ("base_mm", 5.),
            ("tongue_width_mm", 10.),
            ("rise_mm", 4.),
            ("bore_mm", 6.),
        ],
        build: |p| {
            p.less("Tongue narrower than base", "$tongue_width_mm", "$width_mm");
            p.less("Bore clears tongue edges", "$bore_mm", "$tongue_width_mm");
            p.less("Bore clears ends", "$bore_mm", "$length_mm");
            p.derive("overall_mm", add("$base_mm", "$rise_mm"));
            p.block(
                "base",
                json!(["$width_mm", "$base_mm", "$length_mm"]),
                json!([0, half("$base_mm"), 0]),
            );
            p.block(
                "tongue",
                json!(["$tongue_width_mm", "$rise_mm", "$length_mm"]),
                json!([0, add("$base_mm", half("$rise_mm")), 0]),
            );
            p.join("blank", "base", "tongue");
            p.hole("nut", "blank", "y", json!([0, 0, 0]), "$bore_mm");
        },
    },
];
