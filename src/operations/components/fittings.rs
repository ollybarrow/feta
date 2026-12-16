use super::*;

pub(super) const PARTS: &[Recipe] = &[
    Recipe {
        name: "make_pipe_flange",
        description: "Circular pipe flange with a raised neck, through bore and equally spaced \
                      bolt holes on a pitch circle.",
        inputs: &[
            ("outside_mm", 86.),
            ("thickness_mm", 9.),
            ("neck_mm", 42.),
            ("neck_height_mm", 12.),
            ("bore_mm", 32.),
            ("pitch_mm", 64.),
            ("hole_mm", 7.),
            ("count", 6.),
        ],
        build: |p| {
            p.less("Neck surrounds bore", "$bore_mm", "$neck_mm");
            p.less(
                "Bolt holes clear neck",
                add("$neck_mm", "$hole_mm"),
                "$pitch_mm",
            );
            p.less(
                "Bolt holes clear rim",
                add("$pitch_mm", "$hole_mm"),
                "$outside_mm",
            );
            p.chord("$pitch_mm");
            p.less("Bolt holes stay separate", "$hole_mm", "$pitch_chord_mm");
            p.derive("overall_mm", add("$thickness_mm", "$neck_height_mm"));
            p.turn(
                "blank",
                json!([
                    [half("$bore_mm"), 0],
                    [half("$outside_mm"), 0],
                    [half("$outside_mm"), "$thickness_mm"],
                    [half("$neck_mm"), "$thickness_mm"],
                    [half("$neck_mm"), "$overall_mm"],
                    [half("$bore_mm"), "$overall_mm"]
                ]),
            );
            p.feature(
                json!({"id":"hole","op":"cylinder","axis":"y","origin_mm":[half("$pitch_mm"),0,0],
                "radius_mm":half("$hole_mm"),"height_mm":"$thickness_mm"}),
            );
            p.pattern("bolt_circle", "hole");
            p.cut("flange", "blank", "bolt_circle");
        },
    },
    Recipe {
        name: "make_hose_barb",
        description: "Straight hose tail with twin tapered retaining barbs and a plain \
                      mounting stem. Each barb occupies one pitch.",
        inputs: &[
            ("bore_mm", 6.),
            ("root_mm", 9.),
            ("crest_mm", 11.),
            ("pitch_mm", 5.),
            ("stem_mm", 10.),
        ],
        build: |p| {
            p.less("Root surrounds bore", "$bore_mm", "$root_mm");
            p.less("Barbs rise above root", "$root_mm", "$crest_mm");
            p.derive("second_mm", add("$stem_mm", "$pitch_mm"));
            p.derive("length_mm", add("$second_mm", "$pitch_mm"));
            p.turn(
                "barb",
                json!([
                    [half("$bore_mm"), 0],
                    [half("$root_mm"), 0],
                    [half("$root_mm"), "$stem_mm"],
                    [half("$crest_mm"), "$stem_mm"],
                    [half("$root_mm"), "$second_mm"],
                    [half("$crest_mm"), "$second_mm"],
                    [half("$root_mm"), "$length_mm"],
                    [half("$bore_mm"), "$length_mm"]
                ]),
            );
        },
    },
    Recipe {
        name: "make_pipe_reducer",
        description: "Concentric reducer between two outside diameters with a straight land at \
                      each end. Wall is measured radially.",
        inputs: &[
            ("small_mm", 22.),
            ("large_mm", 34.),
            ("wall_mm", 2.),
            ("land_mm", 10.),
            ("transition_mm", 26.),
        ],
        build: |p| {
            p.less("Reducer changes diameter", "$small_mm", "$large_mm");
            p.less("Wall leaves an open inlet", "$wall_mm", half("$small_mm"));
            p.derive("length_mm", add(scale("$land_mm", 2.), "$transition_mm"));
            p.derive("end_mm", add("$land_mm", "$transition_mm"));
            let large = half("$large_mm");
            let small = half("$small_mm");
            let inside_large = sub(large.clone(), "$wall_mm");
            let inside_small = sub(small.clone(), "$wall_mm");
            p.turn(
                "reducer",
                json!([
                    [small, 0],
                    [small, "$land_mm"],
                    [large, "$end_mm"],
                    [large, "$length_mm"],
                    [inside_large, "$length_mm"],
                    [inside_large, "$end_mm"],
                    [inside_small, "$land_mm"],
                    [inside_small, 0]
                ]),
            );
        },
    },
    Recipe {
        name: "make_pipe_elbow",
        description: "Quarter-turn pipe bend with circular bore and open ends. Bend radius \
                      follows the tube centreline.",
        inputs: &[
            ("outside_mm", 18.),
            ("wall_mm", 1.5),
            ("bend_radius_mm", 32.),
        ],
        build: |p| {
            p.less("Wall leaves bore", "$wall_mm", half("$outside_mm"));
            p.less("Bend clears axis", half("$outside_mm"), "$bend_radius_mm");
            p.derive("bore_mm", sub("$outside_mm", scale("$wall_mm", 2.)));
            p.derive(
                "arc_length_mm",
                scale("$bend_radius_mm", std::f64::consts::FRAC_PI_2),
            );
            p.feature(json!({"id":"section","op":"sketch","plane":"xy",
                "profile":{"type":"circle","center_mm":["$bend_radius_mm",0],"radius_mm":half("$outside_mm")},
                "holes":[{"type":"circle","center_mm":["$bend_radius_mm",0],"radius_mm":half("$bore_mm")}]}));
            p.feature(
                json!({"id":"elbow","op":"revolve","sketch":"section","axis":"v","angle_deg":90}),
            );
        },
    },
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
