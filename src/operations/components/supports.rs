use super::*;

pub(super) const PARTS: &[Recipe] = &[
    Recipe {
        name: "make_panel_grommet",
        description: "Cable grommet with a rectangular retaining groove. Panel hole diameter \
                      and panel thickness set nominal groove dimensions.",
        inputs: &[
            ("bore_mm", 9.),
            ("panel_hole_mm", 14.),
            ("panel_mm", 2.),
            ("outside_mm", 20.),
            ("lip_mm", 2.5),
        ],
        build: |p| {
            p.less("Bore fits panel cutout", "$bore_mm", "$panel_hole_mm");
            p.less("Lips overlap panel", "$panel_hole_mm", "$outside_mm");
            p.derive("length_mm", add("$panel_mm", scale("$lip_mm", 2.)));
            let top = add("$lip_mm", "$panel_mm");
            p.turn(
                "grommet",
                json!([
                    [half("$bore_mm"), 0],
                    [half("$outside_mm"), 0],
                    [half("$outside_mm"), "$lip_mm"],
                    [half("$panel_hole_mm"), "$lip_mm"],
                    [half("$panel_hole_mm"), top],
                    [half("$outside_mm"), top],
                    [half("$outside_mm"), "$length_mm"],
                    [half("$bore_mm"), "$length_mm"]
                ]),
            );
        },
    },
    Recipe {
        name: "make_rubber_foot",
        description: "Tapered equipment foot with a fixing bore and recessed screw seat \
                      opening toward the floor.",
        inputs: &[
            ("top_mm", 26.),
            ("base_mm", 20.),
            ("height_mm", 11.),
            ("bore_mm", 5.),
            ("seat_mm", 11.),
            ("recess_mm", 6.),
        ],
        build: |p| {
            p.less("Foot tapers toward floor", "$base_mm", "$top_mm");
            p.less("Seat wider than bore", "$bore_mm", "$seat_mm");
            p.less("Seat leaves contact rim", "$seat_mm", "$base_mm");
            p.less("Recess leaves a roof", "$recess_mm", "$height_mm");
            p.derive("roof_mm", sub("$height_mm", "$recess_mm"));
            p.turn(
                "foot",
                json!([
                    [half("$seat_mm"), 0],
                    [half("$base_mm"), 0],
                    [half("$top_mm"), "$height_mm"],
                    [half("$bore_mm"), "$height_mm"],
                    [half("$bore_mm"), "$recess_mm"],
                    [half("$seat_mm"), "$recess_mm"]
                ]),
            );
        },
    },
    Recipe {
        name: "make_vibration_isolator",
        description: "Cylindrical resilient mount with separate core and two studded end \
                      plates. Stud length is exposed length on each end.",
        inputs: &[
            ("outside_mm", 28.),
            ("core_height_mm", 18.),
            ("plate_mm", 2.),
            ("stud_mm", 6.),
            ("stud_length_mm", 12.),
        ],
        build: |p| {
            p.less("Stud fits plate", "$stud_mm", "$outside_mm");
            p.derive(
                "face_gap_mm",
                add("$core_height_mm", scale("$plate_mm", 2.)),
            );
            p.derive(
                "overall_mm",
                add("$face_gap_mm", scale("$stud_length_mm", 2.)),
            );
            p.cylinder("core", "$outside_mm", "$plate_mm", "$core_height_mm");
            for (id, y, stud_y) in [
                ("bottom", json!(0), scale("$stud_length_mm", -1.)),
                (
                    "top",
                    add("$core_height_mm", "$plate_mm"),
                    json!("$face_gap_mm"),
                ),
            ] {
                let plate = format!("{id}_plate");
                let stud = format!("{id}_stud");
                p.cylinder(&plate, "$outside_mm", y, "$plate_mm");
                p.cylinder(&stud, "$stud_mm", stud_y, "$stud_length_mm");
                p.join(id, &plate, &stud);
            }
            p.outputs = vec!["bottom".into(), "core".into(), "top".into()];
        },
    },
    Recipe {
        name: "make_saddle_clamp",
        description: "Tube saddle with a semicircular channel and two fixing tabs. Tube axis \
                      lies on the underside of the tabs.",
        inputs: &[
            ("tube_mm", 24.),
            ("thickness_mm", 3.),
            ("width_mm", 16.),
            ("span_mm", 62.),
            ("pitch_mm", 46.),
            ("fixing_mm", 5.5),
        ],
        build: |p| {
            p.derive("arch_mm", add("$tube_mm", scale("$thickness_mm", 2.)));
            p.less(
                "Fixings clear arch",
                add("$arch_mm", "$fixing_mm"),
                "$pitch_mm",
            );
            p.less(
                "Fixings clear tab ends",
                add("$pitch_mm", "$fixing_mm"),
                "$span_mm",
            );
            p.less("Fixings clear sides", "$fixing_mm", "$width_mm");
            p.feature(json!({"id":"round","op":"cylinder","axis":"z","origin_mm":[0,0,scale("$width_mm",-0.5)],
                "radius_mm":half("$arch_mm"),"height_mm":"$width_mm"}));
            p.block(
                "mask",
                json!(["$span_mm", "$arch_mm", "$width_mm"]),
                json!([0, half("$arch_mm"), 0]),
            );
            p.feature(json!({"id":"arch","op":"intersect","target":"round","tool":"mask"}));
            p.block(
                "tabs",
                json!(["$span_mm", "$thickness_mm", "$width_mm"]),
                json!([0, half("$thickness_mm"), 0]),
            );
            p.join("blank", "tabs", "arch");
            p.hole("channel", "blank", "z", json!([0, 0, 0]), "$tube_mm");
            p.hole(
                "left",
                "channel",
                "y",
                json!([scale("$pitch_mm", -0.5), 0, 0]),
                "$fixing_mm",
            );
            p.hole(
                "saddle",
                "left",
                "y",
                json!([half("$pitch_mm"), 0, 0]),
                "$fixing_mm",
            );
        },
    },
];
