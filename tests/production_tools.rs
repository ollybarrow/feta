#[path = "production_tools/optimisation.rs"]
mod optimisation;
#[path = "production_tools/package.rs"]
mod package;

use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::f64::consts::PI;

const EDIT: &str = "optimise_for_manufacturing";
const PACK: &str = "prepare_production";

fn example(op: &str) -> Value {
    run(
        &mut Session::default(),
        "discover_tools",
        json!({"name":op}),
    )
    .unwrap()["tool"]["inputSchema"]["examples"][0]
        .take()
}
fn call(op: &str, overrides: Value) -> Value {
    let mut args = example(op);
    for (k, v) in overrides.as_object().unwrap() {
        args[k] = v.clone();
    }
    let out = run(&mut Session::default(), op, args).unwrap_or_else(|e| panic!("{op}: {e:?}"));
    assert_eq!(out["revision"], 0);
    out
}
fn near(v: &Value, x: f64) {
    assert!(
        (v.as_f64().unwrap() - x).abs() < 1e-6 * x.abs().max(1.),
        "{v} vs {x}"
    );
}

#[test]
fn pocket_geometry_depth_and_machine_limits() {
    let op = "cnc_milling";
    let ok = call(op, json!({"maxRpm":3000,"stepDownMm":3}));
    assert_eq!(ok["pass"], true);
    assert_eq!(ok["spindleLimited"], true);
    near(&ok["feedMmMin"], 360.);
    near(&ok["depthPasses"], 3.);
    near(&ok["averageStepDownMm"], 8. / 3.);
    let removed = (2400. - (4. - PI) * 36.) * 8.;
    near(&ok["removedMm3"], removed);
    near(&ok["idealMinutes"], removed / (8. / 3. * 4. * 360.));
    let bad = call(
        op,
        json!({"cornerRadiusMm":1,"fluteLengthMm":6,"maxFeedMmMin":350}),
    );
    assert_eq!(bad["pass"], false);
    assert_eq!(
        bad["issues"],
        json!([
            "internal_radius_too_small",
            "insufficient_flute_length",
            "feed_limit"
        ])
    );
}

#[test]
fn bend_development_preserves_signed_stations_and_reloads() {
    let op = "sheet_metal_bend";
    let result = call(op, json!({"bendsDeg":[90,-90]}));
    let allowance = PI * 3.8 / 2.;
    near(&result["blankLengthMm"], 100. + 2. * allowance);
    near(&result["bends"][0]["centerMm"], 15. + allowance / 2.);
    near(&result["bends"][1]["degrees"], -90.);
    let mut session = Session::default();
    run(&mut session, "load", json!({"scene":result["scene"]})).unwrap();
    let report = run(
        &mut session,
        EDIT,
        json!({"process":"sheet_metal","stockThicknessMm":2}),
    )
    .unwrap();
    assert_eq!(report["pass"], true);
    assert_eq!(report["changes"], json!([]));
    let bad = call(op, json!({"flangesMm":[5,8,12]}));
    assert_eq!(bad["pass"], false);
    assert_eq!(bad["shortFlanges"], json!([2]));
    assert!(bad.get("scene").is_none());
}

#[test]
fn laser_compensates_inner_and_outer_edges_and_checks_the_entire_batch() {
    let op = "laser_cut_plan";
    let layout = call(op, json!({}));
    assert_eq!(layout["pass"], true);
    assert_eq!(layout["rotationDeg"], 90);
    assert_eq!(layout["capacity"], 14);
    assert_eq!(layout["originsMm"][1], json!([43., 2.]));
    let local = &layout["localPath"];
    assert_eq!(local["circleXYRadiusMm"][0], json!([20., 10., 2.4]));
    assert_eq!(local["outerMinMm"], json!([-0.1, -0.1]));
    let path = 6. * (2. * (80.2 + 40.2) + 2. * 4.8 * PI);
    near(&layout["seconds"], path / 25. + 18. * 0.4);
    let over = call(op, json!({"copies":15}));
    assert_eq!(over["unplaced"], 1);
    for bad in [
        json!({"marginMm":0.1}),
        json!({"gapMm":0.3}),
        json!({"holesMm":[[2,5,4]]}),
        json!({"holesMm":[[20,20,2],[21,20,2]]}),
        json!({"holesMm":[[20,20,0.2]]}),
    ] {
        let out = call(op, bad);
        assert_eq!(out["pass"], false);
        assert!(out.get("localPath").is_none());
    }
}

#[test]
fn injection_accounts_for_projected_area_shrink_and_pressure() {
    let op = "injection_moulding";
    let out = call(op, json!({}));
    assert_eq!(out["pass"], true);
    near(&out["cavitySizeMm"][0], 80. / 0.985);
    near(
        &out["requiredClampKN"],
        (2. * 4000. / (0.985 * 0.985) + 250.) * 35. * 1.15 / 1000.,
    );
    near(&out["flowRatio"], 45.);
    let bad = call(
        op,
        json!({"availableClampKN":100,"draftDeg":0.8,"maxFlowRatio":40}),
    );
    assert_eq!(bad["pass"], false);
    assert_eq!(
        bad["issues"],
        json!(["flow_ratio", "draft", "clamp_capacity"])
    );
}

#[test]
fn malformed_values_and_conflicting_settings_are_rejected() {
    for (op, key, bad) in [
        ("cnc_milling", "stepDownMm", json!(0.)),
        ("injection_moulding", "partSizeMm", json!([1, 2])),
        ("injection_moulding", "partProjectedAreaMm2", json!(5000)),
        ("laser_cut_plan", "holesMm", json!([[4, 5, "6"]])),
        ("sheet_metal_bend", "bendsDeg", json!([0, 90])),
        ("sheet_metal_bend", "bendsDeg", json!([90])),
        (PACK, "material", json!("=bad\nrow")),
        (PACK, "quantity", json!(0)),
        (EDIT, "overhangDeg", json!(50)),
        (EDIT, "lockedParts", json!(["unknown"])),
        (EDIT, "minWallMm", json!(5.)),
        (EDIT, "maxBlankMm", json!([1, 2, []])),
    ] {
        let mut input = example(op);
        input[key] = bad;
        assert!(
            run(&mut Session::default(), op, input).is_err(),
            "{op}: {key}"
        );
    }
}
