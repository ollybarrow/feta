use super::*;

// Across-flats dimensions locate the parallel faces at ±flats/2.
// The corners of a regular hexagon lie at radius flats/√3.
fn hex(p: &mut Part, id: &str, flats: &str, y: impl Into<Value>, height: &str) {
    p.derive("corner_radius_mm", json!({"$div":[flats,{"$sqrt":[3]}]}));
    let r = "$corner_radius_mm";
    p.feature(
        json!({"id":"hex","op":"sketch","plane":"xz","origin_mm":[0,y.into(),0],
        "profile":{"type":"polygon","points_mm":[
            [r,0],[half(r),half(flats)],[scale(r,-0.5),half(flats)],
            [scale(r,-1.),0],[scale(r,-0.5),scale(flats,-0.5)],[half(r),scale(flats,-0.5)]
        ]}}),
    );
    p.feature(json!({"id":id,"op":"extrude","sketch":"hex","distance_mm":height}));
}

pub(super) const PARTS: &[Recipe] = &[
    Recipe {
        name: "make_hex_bolt",
        description: "Hex head bolt with length measured under the head.",
        inputs: &[
            ("shank_mm", 6.),
            ("length_mm", 24.),
            ("flats_mm", 10.),
            ("head_height_mm", 4.),
        ],
        build: |p| {
            p.less("Head overhangs shank", "$shank_mm", "$flats_mm");
            p.derive("overall_mm", add("$length_mm", "$head_height_mm"));
            p.cylinder("shank", "$shank_mm", 0, "$length_mm");
            hex(p, "head", "$flats_mm", "$length_mm", "$head_height_mm");
            p.join("bolt", "shank", "head");
        },
    },
    Recipe {
        name: "make_socket_cap_screw",
        description: "Round head screw with a blind hex socket and under-head length.",
        inputs: &[
            ("shank_mm", 5.),
            ("length_mm", 20.),
            ("head_mm", 8.5),
            ("head_height_mm", 5.),
            ("socket_flats_mm", 4.),
            ("socket_depth_mm", 2.5),
        ],
        build: |p| {
            p.less("Head overhangs shank", "$shank_mm", "$head_mm");
            p.less(
                "Socket leaves a floor",
                "$socket_depth_mm",
                "$head_height_mm",
            );
            p.derive("overall_mm", add("$length_mm", "$head_height_mm"));
            p.turn(
                "blank",
                json!([
                    [0, 0],
                    [half("$shank_mm"), 0],
                    [half("$shank_mm"), "$length_mm"],
                    [half("$head_mm"), "$length_mm"],
                    [half("$head_mm"), "$overall_mm"],
                    [0, "$overall_mm"]
                ]),
            );
            hex(
                p,
                "socket",
                "$socket_flats_mm",
                sub("$overall_mm", "$socket_depth_mm"),
                "$socket_depth_mm",
            );
            p.less(
                "Socket corners fit inside head",
                "$corner_radius_mm",
                half("$head_mm"),
            );
            p.cut("screw", "blank", "socket");
        },
    },
    Recipe {
        name: "make_hex_nut",
        description: "Hex nut with a through bore and 45° entry chamfers at both ends. Chamfer \
                      is the radial setback.",
        inputs: &[
            ("flats_mm", 13.),
            ("height_mm", 6.5),
            ("bore_mm", 8.),
            ("chamfer_mm", 0.5),
        ],
        build: |p| {
            p.derive("mouth_mm", add("$bore_mm", scale("$chamfer_mm", 2.)));
            p.less("Chamfers clear flats", "$mouth_mm", "$flats_mm");
            p.less("Central bore remains", "$chamfer_mm", half("$height_mm"));
            hex(p, "blank", "$flats_mm", 0, "$height_mm");
            p.turn(
                "reamer",
                json!([
                    [0, 0],
                    [half("$mouth_mm"), 0],
                    [half("$bore_mm"), "$chamfer_mm"],
                    [half("$bore_mm"), sub("$height_mm", "$chamfer_mm")],
                    [half("$mouth_mm"), "$height_mm"],
                    [0, "$height_mm"]
                ]),
            );
            p.cut("nut", "blank", "reamer");
        },
    },
    Recipe {
        name: "make_countersunk_washer",
        description: "Finishing washer with a flat underside and conical screw seat above a \
                      straight through bore.",
        inputs: &[
            ("outside_mm", 16.),
            ("thickness_mm", 4.),
            ("bore_mm", 5.5),
            ("seat_mm", 11.),
            ("seat_depth_mm", 2.75),
        ],
        build: |p| {
            p.less("Seat widens above bore", "$bore_mm", "$seat_mm");
            p.less("Seat leaves rim", "$seat_mm", "$outside_mm");
            p.less("Seat leaves land", "$seat_depth_mm", "$thickness_mm");
            p.derive("land_mm", sub("$thickness_mm", "$seat_depth_mm"));
            p.turn(
                "washer",
                json!([
                    [half("$bore_mm"), 0],
                    [half("$outside_mm"), 0],
                    [half("$outside_mm"), "$thickness_mm"],
                    [half("$seat_mm"), "$thickness_mm"],
                    [half("$bore_mm"), "$land_mm"]
                ]),
            );
        },
    },
    Recipe {
        name: "make_standoff",
        description: "Hex board standoff with equal blind bores at both ends and an intact \
                      centre web.",
        inputs: &[
            ("flats_mm", 6.),
            ("length_mm", 16.),
            ("bore_mm", 3.),
            ("depth_mm", 6.),
        ],
        build: |p| {
            p.less("Bore clears flats", "$bore_mm", "$flats_mm");
            p.derive("web_mm", sub("$length_mm", scale("$depth_mm", 2.)));
            p.less("Opposite holes remain blind", 0, "$web_mm");
            hex(p, "blank", "$flats_mm", 0, "$length_mm");
            for (id, target, y) in [
                ("lower", "blank", json!(0)),
                ("standoff", "lower", sub("$length_mm", "$depth_mm")),
            ] {
                p.feature(
                    json!({"id":id,"op":"hole","target":target,"axis":"y","center_mm":[0,y,0],
                    "diameter_mm":"$bore_mm","depth_mm":"$depth_mm"}),
                );
            }
        },
    },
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
