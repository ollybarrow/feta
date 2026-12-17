#[path = "design_tools/repair.rs"]
mod repair;
#[path = "design_tools/search.rs"]
mod search;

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
