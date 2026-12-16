use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn call(name: &str, args: Value) -> Value {
    let mut s = Session::default();
    let response = run(&mut s, name, args).unwrap();
    assert_eq!(s.revision, 0);
    assert!(s.scene().parts.is_empty());
    response
}

fn example(name: &str) -> Value {
    call("discover_tools", json!({"name":name}))["tool"]["inputSchema"]["examples"][0].take()
}

fn rejects(name: &str, args: Value) {
    assert!(
        run(&mut Session::default(), name, args.clone()).is_err(),
        "{name} accepted {args}"
    );
}

#[test]
fn stock_and_through_bolt_selection_respect_static_limits_and_tolerance() {
    let r = call(
        "select_engineering",
        json!({"material":"aluminum_6061_t6","process":"cnc",
      "pricePerKg":10,"volumeCm3":100,"axialN":6500,"bolts":4,"gripMm":18,"minClearanceMm":0.3,"diameterErrorMm":0.1}),
    );
    assert_eq!(r["solidMassG"], 270.);
    assert_eq!(r["materialCost"], 2.7);
    // 3250 N exceeds 5.03 mm² * 640 MPa for M3. M4 needs 22.6 mm.
    assert_eq!(r["factoredLoadPerBoltN"], 3250.);
    assert_eq!(r["fastener"]["designation"], "M4 x 25");
    assert_eq!(r["fastener"]["holeMm"], 4.5);
    assert_eq!(r["fastener"]["clearanceRangeMm"], json!([0.3, 0.7]));
    for impossible in [
        json!({"process":"fdm","peakC":200}),
        json!({"material":"pla","stressMpa":30}),
        json!({"axialN":1e8}),
        json!({"gripMm":250}),
    ] {
        let r = call("select_engineering", impossible);
        assert_eq!(r["pass"], false);
        assert!(r["fastener"].is_null());
    }
    for a in [json!({"minClearanceMm":10}), json!({"diameterErrorMm":5})] {
        assert_eq!(
            call("select_engineering", a)["reason"],
            "no_suitable_fastener"
        );
    }
    rejects("select_engineering", json!({"pricePerKg":1}));
    rejects("select_engineering", json!({"bolts":0}));
}

#[test]
fn generated_plate_is_a_closed_drilled_solid_with_consistent_dimensions_and_cost() {
    let a = json!({"brief":"Mounting plate","sizeMm":[100,3,60],"engineering":{"process":"cnc","material":"aluminum_6061_t6","pricePerKg":10.0},
        "requirements":[{"metric":"span_z_mm","part":"base","max":60.1}],"budget":4,"purchasedCost":2});
    let r = call("design_product", a.clone());
    assert_eq!(r["pass"], true);
    assert_eq!(r["recipe"]["args"], a);
    assert_eq!(r["scene"]["parts"].as_array().unwrap().len(), 1);
    assert_eq!(
        r["design"]["features"][0]["holes"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    let diameter = r["design"]["parameters"]["bolt_drill"].as_f64().unwrap();
    let analytic = (100. * 60. - std::f64::consts::PI * diameter.powi(2)) * 3. / 1000.;
    // Native bores use a polygonal preview. CAD circles remain analytic.
    assert!((r["volumeCm3"].as_f64().unwrap() - analytic).abs() < 0.002);
    assert!((r["massG"].as_f64().unwrap() - analytic * 2.7).abs() < 0.01);
    assert!((r["cost"]["subtotal"].as_f64().unwrap() - 2. - analytic * 0.027).abs() < 0.001);
    assert_eq!(r["verification"]["visual"]["pass"], true);
}

#[test]
fn enclosure_replays_and_reports_unknowns_without_claiming_certification() {
    let mut a = example("design_product");
    let kit = call("design_product", a.clone());
    assert_eq!(kit["pass"], true);
    assert_eq!(kit["design"]["outputs"], json!(["base", "frame", "lid"]));
    assert_eq!(kit["design"]["parameters"]["clear_height"], 28.);
    assert_eq!(kit["bom"][3]["quantity"], 4);
    assert_eq!(kit["bom"][2]["cutouts"], 9);
    assert_eq!(
        kit["scene"],
        call("design_product", kit["recipe"]["args"].clone())["scene"]
    );
    a["budget"] = json!(0.01);
    assert_eq!(call("design_product", a.clone())["status"], "failed_checks");
    a["sealed"] = json!(true);
    rejects("design_product", a);
    for args in [
        json!({"brief":"Sealed electronics enclosure"}),
        json!({"brief":"Tray","budget":12}),
        json!({"brief":"Tray","thicknessMm":0.6}),
    ] {
        let r = call("design_product", args);
        assert_eq!(r["status"], "needs_review");
        assert_eq!(r["pass"], false);
        assert!(!r["pending"].as_array().unwrap().is_empty());
    }
    rejects("design_product", json!({"brief":"case","portMm":[150,6]}));
    rejects(
        "design_product",
        json!({"brief":"plate","mountPatternMm":[1,1]}),
    );
    rejects(
        "design_product",
        json!({"brief":"case","engineering":{"gripMm":1}}),
    );
    rejects("design_product", json!({"brief":"something creative"}));
}

#[test]
fn diagnosis_reproduces_regressions_and_preserves_measurement_status() {
    let mut a = example("investigate_failure");
    a["physical"] = json!({"measurements":[{"parameter":"thickness","targetMm":4,"toleranceMm":0.1,"measuredMm":[2.0,2.1]}]});
    let report = call("investigate_failure", a.clone());
    assert_eq!(report["baseline"]["pass"], true);
    assert_eq!(report["findings"][0]["regression"], true);
    assert_eq!(report["physicalStatus"], "failed");
    let mut args = report["retest"]["args"].clone();
    assert!(args.get("scene").is_none() && args.get("physical").is_none());
    args["scene"] = a["scene"].clone();
    let review = call("review_like_engineer", args);
    assert_eq!(review["checks"], report["checks"]);
    assert_eq!(review["pass"], false);
    assert_eq!(
        call("review_like_engineer", example("review_like_engineer"))["physicalStatus"],
        "unmeasured"
    );
    let mut team = example("run_engineering_team");
    let scene = team.as_object_mut().unwrap().remove("scene").unwrap();
    let checked = call("review_like_engineer", json!({"scene":scene,"team":team}));
    assert_eq!(checked["team"]["pass"], true);
    team["backend"] = json!("worker");
    rejects("review_like_engineer", json!({"scene":scene,"team":team}));
}

#[test]
fn failed_bounds_never_return_a_scene_and_a_success_is_replayed() {
    let mut a = example("repair_until_valid");
    let r = call("repair_until_valid", a.clone());
    assert_eq!(r["requirements"], a["requirements"]);
    assert_eq!(r["evaluated"], 2);
    assert_eq!(r["trials"][0]["pass"], false);
    assert_eq!(r["best"]["overrides"]["height"], 0.004);
    assert_eq!(r["verification"]["pass"], true);
    a["ranges"]["height"] = json!([0.002, 0.003]);
    let failed = call("repair_until_valid", a.clone());
    assert_eq!(failed["status"], "search_exhausted");
    assert_eq!(failed["evaluated"], a["budget"]);
    assert!(failed.get("best").is_none());
    assert_eq!(failed["passed"], 0);
    for row in failed["trials"].as_array().unwrap() {
        assert!((0.002..=0.003).contains(&row["overrides"]["height"].as_f64().unwrap()));
        assert!(row.get("scene").is_none());
    }
    a.as_object_mut().unwrap().remove("requirements");
    rejects("repair_until_valid", a);
}

#[test]
fn repair_reanalyses_load_and_manufacturing_at_the_proposed_section() {
    let mut a = example("repair_until_valid");
    a["scene"]["parts"][0]["shape"]["size"] = json!([0.2, 0.002, 0.010]);
    a["loadCase"] = json!({"part":"bar","spanAxis":"x","loadAxis":"y","support":"fixed_min",
        "loads":[{"at":1,"forceN":-10}],"material":"aluminum_6061_t6","maxDeflectionMm":1});
    a["requirements"] = json!([{"metric":"safety_factor","min":3}]);
    a["manufacture"] = json!({"wallMm":1.0,"overhangDeg":45});
    a["visual"] = json!({"requiredParts":["bar"]});
    let r = call("repair_until_valid", a);
    assert_eq!(r["trials"][0]["evidence"]["loadCase"], false);
    assert_eq!(r["pass"], true);
    for check in ["manufacture", "loadCase", "visual"] {
        assert_eq!(r["verification"][check]["pass"], true, "{check}");
    }
    assert!(r["best"]["overrides"]["height"].as_f64().unwrap() > 0.006);
}

#[test]
fn deterministic_search_ranks_only_feasible_designs_and_tracks_tradeoffs() {
    let mut a = example("generate_alternatives");
    a["budget"] = json!(256);
    a["objectives"] =
        json!([{"metric":"volume_mm3","direction":"min"},{"metric":"span_y_mm","direction":"max"}]);
    let r = call("generate_alternatives", a.clone());
    assert_eq!(r["evaluated"], 256);
    assert_eq!(
        r["pareto"].as_array().unwrap().len(),
        r["passed"].as_u64().unwrap() as usize
    );
    assert_eq!(r["alternatives"].as_array().unwrap().len(), 2);
    assert_eq!(r["ranking"][0], r["best"]["name"]);
    assert_eq!(r, call("generate_alternatives", a));
    let mut compare = example("compare_prototypes");
    assert_eq!(
        call("compare_prototypes", compare.clone())["ranking"],
        json!(["deep"])
    );
    compare["prototypes"][1]["name"] = json!("THIN");
    rejects("compare_prototypes", compare);
}

#[test]
fn search_rejects_invalid_ranges_budgets_and_scene_substitution() {
    let base = example("generate_alternatives");
    for patch in [
        json!({"ranges":{"unknown":[0,1]}}),
        json!({"ranges":{"height":[0.01,0.02]}}),
        json!({"ranges":{"height":[0.002,0.002]}}),
        json!({"budget":513}),
        json!({"budget":65,"visual":{}}),
        json!({"visual":{"scene":base["scene"]}}),
        json!({"visual":{"autoCorrect":true}}),
        json!({"objectives":[]}),
    ] {
        let mut a = base.clone();
        a.as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        rejects("generate_alternatives", a);
    }
}

#[test]
fn product_minimum_web_and_process_constraints_are_applied_to_the_cut_list() {
    rejects(
        "design_product",
        json!({"brief":"plate","mountPatternMm":[3,3]}),
    );
    let stock = call(
        "design_product",
        json!({"brief":"laser plate","engineering":{"material":"pla"}}),
    );
    assert_eq!(stock["status"], "no_hardware_or_stock");
    let r = call(
        "design_product",
        json!({"brief":"unvented unsealed enclosure"}),
    );
    assert_eq!(r["pass"], true);
    assert_eq!(r["bom"][2]["cutouts"], 4);
    let part = call(
        "design_product",
        json!({"brief":"plate","mountDiameterMm":25,"mountPatternMm":[30,30],"requirements":[{"metric":"volume_mm3","max":15000}]}),
    );
    assert_eq!(part["pass"], true);
}

#[test]
fn a_new_contact_pair_is_a_regression_even_if_both_scenes_have_contact() {
    let scene = |id: &str| {
        json!({"version":1,"name":"fixture","parts":[
        {"name":"bar","shape":{"type":"box","size":[0.1,0.02,0.02]}},
        {"name":id,"shape":{"type":"box","size":[0.02,0.02,0.02],"center":[0.05,0.,0.]}}]})
    };
    let report = call(
        "investigate_failure",
        json!({"baseline":scene("old"),"scene":scene("new")}),
    );
    let issue = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|issue| issue["code"] == "contact")
        .unwrap();
    assert_eq!(issue["regression"], true);
    assert_eq!(issue["pair"], json!(["bar", "new"]));
    let mut a = example("compare_prototypes");
    a["objectives"] = json!([{"metric":"interference_pairs","direction":"min"}]);
    a["prototypes"][0]["scene"] = scene("new");
    a["requirements"] = json!([]);
    let r = call("compare_prototypes", a.clone());
    assert_eq!(r["ranking"], json!(["deep", "thin"]));
    assert_eq!(r["best"]["values"][0], 0.);
    a["objectives"][0]["direction"] = json!({"min":null});
    rejects("compare_prototypes", a);
}

#[test]
fn a_bad_candidate_can_be_repaired_but_a_malformed_check_is_an_error() {
    let mut a = example("repair_until_valid");
    a["plan"]["parameters"]["height"] = json!(0.);
    a["ranges"]["height"] = json!([0., 0.01]);
    let r = call("repair_until_valid", a);
    assert_eq!(r["pass"], true);
    assert!(r["trials"][0]["evidence"]["error"].is_string());
    let mut a = example("compare_prototypes");
    a["visual"] = json!({"mispelled":true});
    rejects("compare_prototypes", a);
}

#[test]
fn integer_shape_controls_are_sampled_as_integers() {
    let mut a = example("repair_until_valid");
    a["scene"]["parts"][0]["shape"] = json!({"type":"radial_pattern","axis":[0,1,0],"count":2,
        "shape":{"type":"box","size":[0.01,0.01,0.01],"center":[0.03,0,0]}});
    a["ranges"] = json!({"num":[2,7]});
    a["plan"] = json!({"parameters":{"num":2},"dimensions":[{"part":"bar","path":"/shape/count","value":"$num"}]});
    a["requirements"] = json!([{"metric":"triangles","min":36,"max":36}]);
    let r = call("repair_until_valid", a);
    assert_eq!(r["best"]["overrides"]["num"], 3.);
    assert_eq!(r["measured"], r["evaluated"]);
}
