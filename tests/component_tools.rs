//! Component calls are read-only. Their returned CAD documents must remain
//! editable, including when passed to other tools in a fresh session.
use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn examples(s: &mut Session) -> Vec<(String, Value)> {
    let group = run(s, "discover_tools", json!({"group":"components"})).unwrap();
    let names = group["groups"]["components"].as_array().unwrap();
    assert!(names.len() >= 32);
    names
        .iter()
        .map(|name| {
            let info = run(s, "discover_tools", json!({"name":name})).unwrap();
            let args = info["tool"]["inputSchema"]["examples"][0].clone();
            (name.as_str().unwrap().into(), args)
        })
        .collect()
}

fn close(value: &Value, expected: f64) {
    assert!(
        (value.as_f64().unwrap() - expected).abs() < 1e-8,
        "{value} vs {expected}"
    );
}

#[test]
fn component_formulas_scale_and_constraints_survive_export() {
    let mut s = Session::default();
    for (name, args) in examples(&mut s) {
        let out = run(&mut s, &name, args.clone()).unwrap();
        let mut overrides = json!({});
        for (field, input) in args.as_object().unwrap() {
            assert_eq!(&out["design"]["parameters"][field], input);
            if field.ends_with("_mm") {
                overrides[field] = json!(2. * input.as_f64().unwrap());
            }
        }
        let scaled = run(
            &mut Session::default(),
            "cad_history",
            json!({"design":out["design"],"overrides":overrides}),
        )
        .unwrap();
        assert_eq!(scaled["outputs"], out["outputs"]);
        for (field, measure) in out["parameters"].as_object().unwrap() {
            if field.ends_with("_mm") {
                close(&scaled["parameters"][field], 2. * measure.as_f64().unwrap());
            }
        }
        let field = overrides.as_object().unwrap().keys().next().unwrap();
        let invalid = json!({"design":out["design"],"overrides":{(field):0}});
        let err = run(&mut s, "cad_history", invalid).unwrap_err();
        assert_eq!(err.code, "dimension_constraint", "{name}");
    }
    assert_eq!(s.revision, 0);
}

#[test]
fn mounting_rail_recomputes_length_origin_and_pattern_after_edit() {
    let mut s = Session::default();
    let rail = run(
        &mut s,
        "make_mounting_rail",
        json!({
            "width_mm":20,"height_mm":12,"margin_mm":15,"pitch_mm":25,"count":3,
            "bore_mm":6,"seat_mm":10,"seat_depth_mm":4
        }),
    )
    .unwrap();
    close(&rail["parameters"]["length_mm"], 80.);
    let edited = run(
        &mut s,
        "cad_history",
        json!({
            "design":rail["design"],"overrides":{"pitch_mm":30,"count":6}
        }),
    )
    .unwrap();
    let features = edited["features"].as_array().unwrap();
    let bar = &features.iter().find(|f| f["id"] == "bar").unwrap()["resolved"];
    let row = &features.iter().find(|f| f["id"] == "row").unwrap()["resolved"];
    close(&bar["size_mm"][2], 180.);
    close(&bar["center_mm"][2], 75.);
    assert_eq!(row["count"], 6);
    close(&row["step_mm"][2], 30.);
    assert_eq!(s.revision, 0);
}

#[test]
fn bearing_checks_radial_space_pitch_and_separate_outputs() {
    let mut s = Session::default();
    let mut args = json!({"bore_mm":20,"outside_mm":40,"width_mm":12,
        "race_wall_mm":2,"clearance_mm":0.1,"count":12});
    let out = run(&mut s, "make_roller_bearing", args.clone()).unwrap();
    assert_eq!(
        out["outputs"],
        json!(["inner_race", "outer_race", "rollers"])
    );
    close(&out["parameters"]["pitch_mm"], 30.);
    close(
        &out["parameters"]["pitch_chord_mm"],
        30. * (std::f64::consts::PI / 12.).sin(),
    );
    close(&out["parameters"]["roller_mm"], 5.8);
    close(&out["parameters"]["roller_length_mm"], 11.8);
    for count in [json!(1), json!(17), json!(129), json!(4.5)] {
        args["count"] = count;
        assert!(run(&mut s, "make_roller_bearing", args.clone()).is_err());
    }
    args["count"] = json!(12);
    args["race_wall_mm"] = json!(5);
    let err = run(&mut s, "make_roller_bearing", args).unwrap_err();
    assert_eq!(err.code, "dimension_constraint");
}

#[test]
fn rejects_infeasible_dimensions_and_stale_requests() {
    let mut s = Session::default();
    for (name, args) in [
        (
            "make_pipe_elbow",
            json!({"outside_mm":20,"wall_mm":2,"bend_radius_mm":10}),
        ),
        (
            "make_standoff",
            json!({"flats_mm":6,"length_mm":10,"bore_mm":3,"depth_mm":5}),
        ),
        (
            "make_socket_cap_screw",
            json!({"shank_mm":4,"length_mm":12,"head_mm":8,"head_height_mm":5,"socket_flats_mm":7,"socket_depth_mm":3}),
        ),
        (
            "make_split_clamp",
            json!({"width_mm":50,"height_mm":24,"depth_mm":14,"bore_mm":16,"gap_mm":1,"pitch_mm":21,"fixing_mm":5}),
        ),
    ] {
        assert_eq!(
            run(&mut s, name, args).unwrap_err().code,
            "dimension_constraint",
            "{name}"
        );
    }
    let err = run(
        &mut s,
        "make_pipe_elbow",
        json!({
            "outside_mm":18,"wall_mm":2,"bend_radius_mm":32,"ifRevision":1
        }),
    )
    .unwrap_err();
    assert_eq!(err.code, "revision_conflict");
    assert_eq!(s.revision, 0);
}

#[test]
#[ignore = "requires optional Open CASCADE backend"]
fn build_component_examples_as_step() {
    let mut s = Session::default();
    for (name, args) in examples(&mut s) {
        let out = run(&mut s, &name, args.clone()).unwrap();
        let step = run(
            &mut s,
            "cad_build",
            json!({"design":out["design"],"format":"step"}),
        )
        .unwrap_or_else(|err| panic!("{name} failed: {}", err.message));
        assert_eq!(step["outputs"], out["outputs"]);
        let parts = step["parts"].as_array().unwrap();
        assert_eq!(parts.len(), out["outputs"].as_array().unwrap().len());
        for part in parts {
            let expected = if part["name"] == "rollers" {
                args["count"].as_u64().unwrap()
            } else {
                1
            };
            assert_eq!(part["solids"], expected, "{name}");
            assert!(part["volume_mm3"].as_f64().unwrap() > 0.);
        }
    }
}
