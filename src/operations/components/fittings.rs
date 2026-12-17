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
];
