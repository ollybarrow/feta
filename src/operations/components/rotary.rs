use super::*;

fn tube(p: &mut Part, id: &str, inner: &str, outer: &str, width: &str) {
    p.turn(
        id,
        json!([
            [half(inner), 0],
            [half(outer), 0],
            [half(outer), width],
            [half(inner), width]
        ]),
    );
}

fn set_screw(p: &mut Part, id: &str, target: &str, y: Value) {
    p.feature(
        json!({"id":id,"op":"hole","target":target,"axis":"x","center_mm":[0,y,0],
        "diameter_mm":"$screw_mm","depth_mm":half("$outside_mm")}),
    );
}

pub(super) const PARTS: &[Recipe] = &[
    Recipe {
        name: "make_flanged_bushing",
        description: "Sleeve bearing with an integral thrust flange. Sleeve length excludes \
                      flange.",
        inputs: &[
            ("bore_mm", 10.),
            ("sleeve_mm", 14.),
            ("length_mm", 18.),
            ("flange_mm", 22.),
            ("thickness_mm", 2.),
        ],
        build: |p| {
            p.less("Bore leaves wall", "$bore_mm", "$sleeve_mm");
            p.less("Flange overhangs sleeve", "$sleeve_mm", "$flange_mm");
            p.derive("wall_mm", half(sub("$sleeve_mm", "$bore_mm")));
            p.derive("overall_mm", add("$length_mm", "$thickness_mm"));
            p.turn(
                "bushing",
                json!([
                    [half("$bore_mm"), 0],
                    [half("$sleeve_mm"), 0],
                    [half("$sleeve_mm"), "$length_mm"],
                    [half("$flange_mm"), "$length_mm"],
                    [half("$flange_mm"), "$overall_mm"],
                    [half("$bore_mm"), "$overall_mm"]
                ]),
            );
        },
    },
    Recipe {
        name: "make_shaft_collar",
        description: "Shaft stop collar with a single radial set screw bore through one wall.",
        inputs: &[
            ("outside_mm", 26.),
            ("width_mm", 12.),
            ("bore_mm", 12.),
            ("screw_mm", 5.),
        ],
        build: |p| {
            p.less("Bore leaves wall", "$bore_mm", "$outside_mm");
            p.less("Screw clears axial ends", "$screw_mm", "$width_mm");
            p.less("Screw opens into bore", "$screw_mm", "$bore_mm");
            p.derive("wall_mm", half(sub("$outside_mm", "$bore_mm")));
            tube(p, "ring", "$bore_mm", "$outside_mm", "$width_mm");
            set_screw(p, "collar", "ring", half("$width_mm"));
        },
    },
    Recipe {
        name: "make_feed_roller",
        description: "Feed roller with separate replaceable tread and bored hub. Both bodies \
                      have equal width and nominal contact.",
        inputs: &[
            ("bore_mm", 8.),
            ("hub_mm", 24.),
            ("outside_mm", 34.),
            ("width_mm", 22.),
        ],
        build: |p| {
            p.less("Bore fits hub", "$bore_mm", "$hub_mm");
            p.less("Tread surrounds hub", "$hub_mm", "$outside_mm");
            p.derive("tread_mm", half(sub("$outside_mm", "$hub_mm")));
            p.derive(
                "travel_per_turn_mm",
                scale("$outside_mm", std::f64::consts::PI),
            );
            tube(p, "hub", "$bore_mm", "$hub_mm", "$width_mm");
            tube(p, "tread", "$hub_mm", "$outside_mm", "$width_mm");
            p.outputs = vec!["hub".into(), "tread".into()];
        },
    },
    Recipe {
        name: "make_roller_bearing",
        description: "Uncaged cylindrical roller bearing with equal race walls. Clearance \
                      applies per radial face and per axial end.",
        inputs: &[
            ("bore_mm", 20.),
            ("outside_mm", 42.),
            ("width_mm", 12.),
            ("race_wall_mm", 2.5),
            ("clearance_mm", 0.1),
            ("count", 12.),
        ],
        build: |p| {
            let walls = scale("$race_wall_mm", 2.);
            let gaps = scale("$clearance_mm", 2.);
            p.derive("inner_od_mm", add("$bore_mm", walls.clone()));
            p.derive("outer_id_mm", sub("$outside_mm", walls));
            p.derive("pitch_mm", half(add("$inner_od_mm", "$outer_id_mm")));
            p.derive(
                "roller_mm",
                sub(half(sub("$outer_id_mm", "$inner_od_mm")), gaps.clone()),
            );
            p.derive("roller_length_mm", sub("$width_mm", gaps));
            p.chord("$pitch_mm");
            p.less("Rollers fit between races", 0, "$roller_mm");
            p.less("End clearance leaves roller length", 0, "$roller_length_mm");
            p.less("Rollers remain separate", "$roller_mm", "$pitch_chord_mm");
            tube(p, "inner_race", "$bore_mm", "$inner_od_mm", "$width_mm");
            tube(p, "outer_race", "$outer_id_mm", "$outside_mm", "$width_mm");
            p.feature(
                json!({"id":"roller","op":"cylinder","axis":"y","height_mm":"$roller_length_mm",
                "origin_mm":[half("$pitch_mm"),"$clearance_mm",0],"radius_mm":half("$roller_mm")}),
            );
            p.pattern("rollers", "roller");
            p.outputs = vec!["inner_race".into(), "outer_race".into(), "rollers".into()];
        },
    },
    Recipe {
        name: "make_v_pulley",
        description: "Single V-belt pulley with a flat groove floor. Mouth and floor are axial \
                      widths, depth is radial.",
        inputs: &[
            ("outside_mm", 72.),
            ("bore_mm", 12.),
            ("width_mm", 18.),
            ("mouth_mm", 12.),
            ("floor_mm", 5.),
            ("depth_mm", 8.),
        ],
        build: |p| {
            p.derive("root_radius_mm", sub(half("$outside_mm"), "$depth_mm"));
            p.less("Groove clears bore", half("$bore_mm"), "$root_radius_mm");
            p.less("Mouth wider than floor", "$floor_mm", "$mouth_mm");
            p.less("Mouth leaves two rims", "$mouth_mm", "$width_mm");
            let outer = half("$outside_mm");
            p.turn(
                "pulley",
                json!([
                    [half("$bore_mm"), 0],
                    [outer, 0],
                    [outer, half(sub("$width_mm", "$mouth_mm"))],
                    ["$root_radius_mm", half(sub("$width_mm", "$floor_mm"))],
                    ["$root_radius_mm", half(add("$width_mm", "$floor_mm"))],
                    [outer, half(add("$width_mm", "$mouth_mm"))],
                    [outer, "$width_mm"],
                    [half("$bore_mm"), "$width_mm"]
                ]),
            );
        },
    },
    Recipe {
        name: "make_shaft_coupling",
        description: "Rigid reducing coupling with two radial set screw bores. Each shaft \
                      occupies half the length.",
        inputs: &[
            ("outside_mm", 24.),
            ("length_mm", 32.),
            ("small_bore_mm", 6.),
            ("large_bore_mm", 10.),
            ("screw_mm", 4.),
        ],
        build: |p| {
            p.less("Bores form a shoulder", "$small_bore_mm", "$large_bore_mm");
            p.less("Bores leave wall", "$large_bore_mm", "$outside_mm");
            p.less("Screws fit bores", "$screw_mm", "$small_bore_mm");
            p.derive("engagement_mm", half("$length_mm"));
            p.less(
                "Screws fit shaft engagements",
                "$screw_mm",
                "$engagement_mm",
            );
            p.turn(
                "blank",
                json!([
                    [half("$small_bore_mm"), 0],
                    [half("$outside_mm"), 0],
                    [half("$outside_mm"), "$length_mm"],
                    [half("$large_bore_mm"), "$length_mm"],
                    [half("$large_bore_mm"), "$engagement_mm"],
                    [half("$small_bore_mm"), "$engagement_mm"]
                ]),
            );
            set_screw(p, "first", "blank", scale("$length_mm", 0.25));
            set_screw(p, "coupling", "first", scale("$length_mm", 0.75));
        },
    },
];
