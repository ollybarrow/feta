use super::*;

fn sample() -> (Session, Value) {
    let mut base = Session::default();
    base.load(serde_json::from_str(include_str!("../../examples/tolerance/scene.json")).unwrap())
        .unwrap();
    (
        base,
        serde_json::from_str(include_str!("../../examples/tolerance/plan.json")).unwrap(),
    )
}

fn close(actual: &Value, expected: f64) {
    assert!(
        (actual.as_f64().unwrap() - expected).abs() < 1e-9,
        "{actual} != {expected}"
    )
}

#[test]
fn sample_remeasures_the_copy_and_accounts_for_flats() {
    let (base, plan) = sample();
    let original = base.scene();
    let (copy, report) = solve(&base, &plan).unwrap();
    assert_eq!(base.scene(), original);
    assert_ne!(copy, original);
    assert_eq!(report["pass"], true, "{report}");
    assert_eq!(report["results"].as_array().unwrap().len(), 4);
    let flat = (std::f64::consts::PI / 96.).cos();
    let dim = &report["dimensions"]["sleeve_id"];
    close(&dim["source_mm"], 8.15 * flat);
    close(&dim["geometry_mm"], 8.25 / 0.99 * flat);
    close(&dim["nominal_mm"], 8.25 * flat);
    let mut check = Session::default();
    check.load(copy).unwrap();
    let (_, revised) = solve(
        &check,
        &json!({"version":1,"dimensions":{"diameter":{"part":"Sleeve","feature":"bore"}}}),
    )
    .unwrap();
    close(
        &revised["dimensions"]["diameter"]["nominal_mm"],
        8.25 / 0.99,
    );
    close(&report["fits"][0]["min_mm"], 8.25 * flat - 0.04 - 8.02);
    close(&report["fits"][1]["max_mm"], -0.03);
    close(&report["fits"][2]["suggested_drill_mm"], 3.4);
    close(&report["stacks"][0]["min_mm"], 5.76);
    close(&report["stacks"][0]["max_mm"], 6.22);
    assert!(csv(&report).contains("fit,\"Pressed dowel\",press,-0.05,-0.07,-0.03"));
}

#[test]
fn separates_transition_from_line_contact_and_guaranteed_clearance() {
    let plan = json!({"version":1,"dimensions":{
        "a":{"nominal_mm":10.1,"tolerance_mm":0.1},
        "b":{"nominal_mm":10,"tolerance_mm":0.1},
        "c":{"nominal_mm":10}
    },"fits":[
        {"name":"transition","kind":"transition","hole":"a","shaft":"b"},
        {"name":"nominal OK","kind":"sliding","hole":"a","shaft":"b","min_clearance_mm":0.05,"max_clearance_mm":0.15},
        {"name":"line","kind":"clearance","hole":"a","shaft":"c"}
    ]});
    let (_, r) = solve(&Session::default(), &plan).unwrap();
    assert_eq!(r["pass"], false);
    assert_eq!(r["fits"][0]["pass"], true);
    assert_eq!(r["fits"][1]["issues"].as_array().unwrap().len(), 3);
    assert_eq!(r["fits"][2]["actual"], "possible_contact");
    assert_eq!(r["warnings"].as_array().unwrap().len(), 4);
}

#[test]
fn stack_combines_independent_repetitions_at_inclusive_limits() {
    let plan = json!({"version":1,"dimensions":{
        "shim":{"nominal_mm":1,"plus_mm":0.04,"minus_mm":0.02},
        "gap":{"nominal_mm":8,"plus_mm":0.1,"minus_mm":0.2}
    },"stacks":[
        {"name":"=test,\"quote\"","add":["gap"],"subtract":["shim","shim"],"min_mm":5.72,"max_mm":6.14},
        {"name":"tight","add":["gap"],"subtract":["shim","shim"],"min_mm":5.73}
    ]});
    let (_, r) = solve(&Session::default(), &plan).unwrap();
    close(&r["stacks"][0]["min_mm"], 5.72);
    close(&r["stacks"][0]["max_mm"], 6.14);
    assert_eq!(r["stacks"][0]["pass"], true);
    assert_eq!(r["stacks"][1]["pass"], false);
    assert!(csv(&r).contains("\"'=test,\"\"quote\"\"\""));
}

#[test]
fn signed_shaft_allowance_and_custom_fastener() {
    let (base, _) = sample();
    let plan = json!({"version":1,
        "adjustments":[{"part":"Dowel","shaft_allowance_mm":-0.15}],
        "dimensions":{"shaft":{"part":"Dowel","feature":"shaft"},"hole":{"nominal_mm":6}},
        "fits":[{"name":"custom","kind":"fastener","hole":"hole","shaft":"shaft"}]
    });
    let (_, r) = solve(&base, &plan).unwrap();
    assert_eq!(r["pass"], true);
    close(&r["fits"][0]["min_mm"], 0.1);
}

#[test]
fn compensation_keeps_box_center_and_changes_size() {
    let mut base = Session::default();
    base.load(
        serde_json::from_value(json!({"version":1,"name":"case","parts":[
            {"name":"box","shape":{"type":"box","center":[1,0,0],"size":[0.09,0.03,0.06]}}
        ]}))
        .unwrap(),
    )
    .unwrap();
    let plan = json!({
        "version":1, "dimensions":{"width":{"part":"box","feature":"x"}},
        "adjustments":[{"part":"box","shrink_percent":10}]
    });
    let (copy, r) = solve(&base, &plan).unwrap();
    let crate::model::Shape::Box { center, .. } = &copy.parts[0].shape else {
        panic!()
    };
    assert_eq!(*center, [1., 0., 0.]);
    close(&r["dimensions"]["width"]["geometry_mm"], 100.);
    close(&r["dimensions"]["width"]["nominal_mm"], 90.);
}

#[test]
fn invalid_plans_are_errors_and_leave_the_source_untouched() {
    let (base, _) = sample();
    let before = base.scene();
    for (bad, why) in [
        (
            json!({"dimensions":{"a":{"nominal_mm":1,"plus_mm":-0.01}}}),
            "nonnegative",
        ),
        (
            json!({"dimensions":{"a":{"nominal_mm":1,"tolerance_mm":0.1,"minus_mm":0.2}}}),
            "separate",
        ),
        (
            json!({"dimensions":{"a":{"part":"Dowel","feature":"bore"}}}),
            "annular",
        ),
        (
            json!({"dimensions":{"a":{"part":"missing","feature":"x"}}}),
            "unknown part",
        ),
        (
            json!({"adjustments":[{"part":"Slide pin","shaft_allowance_mm":1}]}),
            "simple circular",
        ),
        (
            json!({"adjustments":[{"part":"Sleeve","bore_allowance_mm":8}]}),
            "wall",
        ),
        (
            json!({"adjustments":[{"part":"Sleeve","shrink_percent":100}]}),
            "shrink_percent",
        ),
        (
            json!({"adjustments":[{"part":"Spacer"},{"part":"Spacer"}]}),
            "duplicate",
        ),
        (
            json!({"stacks":[{"name":"s","add":["a"],"min_mm":2,"max_mm":1}]}),
            "minimum limit",
        ),
        (
            json!({"fits":[{"name":"f","kind":"clearance","hole":"a","shaft":"missing"}]}),
            "unknown dimension",
        ),
        (json!({"typo":true}), "unknown field"),
    ] {
        let mut plan = json!({"version":1,"dimensions":{"a":{"nominal_mm":1}}});
        plan.as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        let err = solve(&base, &plan).unwrap_err();
        assert!(err.contains(why), "{err}");
        assert_eq!(base.scene(), before);
    }
}
