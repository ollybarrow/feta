use super::*;

pub(super) const PARTS: &[Recipe] = &[
    Recipe {
        name: "make_hand_knob",
        description: "Scalloped hand knob with bored boss. Count sets the number of radial \
                      finger recesses.",
        inputs: &[
            ("outside_mm", 48.),
            ("thickness_mm", 12.),
            ("boss_mm", 18.),
            ("boss_height_mm", 8.),
            ("bore_mm", 8.),
            ("scallop_mm", 14.),
            ("count", 8.),
        ],
        build: |p| {
            p.less("Boss surrounds bore", "$bore_mm", "$boss_mm");
            p.less(
                "Scallops clear boss",
                add("$boss_mm", "$scallop_mm"),
                "$outside_mm",
            );
            p.chord("$outside_mm");
            p.less(
                "Finger recesses stay separate",
                "$scallop_mm",
                "$pitch_chord_mm",
            );
            p.derive("overall_mm", add("$boss_height_mm", "$thickness_mm"));
            p.turn(
                "blank",
                json!([
                    [half("$bore_mm"), 0],
                    [half("$boss_mm"), 0],
                    [half("$boss_mm"), "$boss_height_mm"],
                    [half("$outside_mm"), "$boss_height_mm"],
                    [half("$outside_mm"), "$overall_mm"],
                    [half("$bore_mm"), "$overall_mm"]
                ]),
            );
            p.feature(json!({"id":"scallop","op":"cylinder","axis":"y",
                "origin_mm":[half("$outside_mm"),0,0],"radius_mm":half("$scallop_mm"),"height_mm":"$overall_mm"}));
            p.pattern("recesses", "scallop");
            p.cut("knob", "blank", "recesses");
        },
    },
    Recipe {
        name: "make_keyed_shaft",
        description: "Stepped shaft with a rectangular keyseat open at the journal end. Key \
                      depth is measured inwards from the crest.",
        inputs: &[
            ("body_mm", 22.),
            ("body_length_mm", 36.),
            ("journal_mm", 16.),
            ("journal_length_mm", 20.),
            ("key_width_mm", 5.),
            ("key_depth_mm", 3.),
            ("key_length_mm", 15.),
        ],
        build: |p| {
            p.less("Journal smaller than body", "$journal_mm", "$body_mm");
            p.less(
                "Key ends before shoulder",
                "$key_length_mm",
                "$journal_length_mm",
            );
            p.less(
                "Key stays above centre",
                "$key_depth_mm",
                half("$journal_mm"),
            );
            p.derive("floor_height_mm", sub(half("$journal_mm"), "$key_depth_mm"));
            p.less(
                "Full key floor fits inside journal",
                json!({"$hypot":[half("$key_width_mm"),"$floor_height_mm"]}),
                half("$journal_mm"),
            );
            p.derive("overall_mm", add("$body_length_mm", "$journal_length_mm"));
            p.turn(
                "blank",
                json!([
                    [0, 0],
                    [half("$journal_mm"), 0],
                    [half("$journal_mm"), "$journal_length_mm"],
                    [half("$body_mm"), "$journal_length_mm"],
                    [half("$body_mm"), "$overall_mm"],
                    [0, "$overall_mm"]
                ]),
            );
            p.block(
                "keyseat",
                json!([
                    "$key_width_mm",
                    "$key_length_mm",
                    scale("$key_depth_mm", 2.)
                ]),
                json!([0, half("$key_length_mm"), half("$journal_mm")]),
            );
            p.cut("shaft", "blank", "keyseat");
        },
    },
];
