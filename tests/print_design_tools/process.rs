use super::{check, near};
use serde_json::json;
use std::f64::consts::PI;

#[test]
fn bead_area_volume_and_material_balance() {
    let area = 0.2 * 0.25 + PI * 0.01;
    let flow = check("flow_limit", json!({}));
    near(&flow["maxSpeedMmS"], 12. / area);
    let extrusion = check("extrusion_length", json!({}));
    near(&extrusion["massG"], area * 1.2 * 1.24);
    near(
        &extrusion["feedMm"],
        area * 1200. / (PI * 0.875_f64.powi(2)),
    );
    let spool = check("spool_remaining", json!({}));
    assert_eq!(spool["completeJobs"], 5);
    near(&spool["unusedG"], 40.);
    near(&spool["lengthM"], 440. / (PI * 0.875_f64.powi(2) * 1.24));
    let infill = check("infill_spacing", json!({}));
    near(&infill["pitchMm"], area / 0.04);
    let wall = check("wall_paths", json!({}));
    near(&wall["spacingMm"], (1.6 - 0.2 * (1. - PI / 4.)) / 4.);
    assert_eq!(wall["paths"], 4);
    let brim = check("brim", json!({"loops":1,"lineWidthMm":0.4}));
    near(&brim["pathMm"], 130. + 2. * PI * 0.3);
    let purge = check("purge", json!({}));
    near(&purge["massG"], 4.2 * 1.24 + 7.75 * 1.27);
}

#[test]
fn inclined_surfaces_layer_limits_and_toolpaths() {
    let layers = check(
        "layer_schedule",
        json!({"heightMm":1,"firstMm":0.25,"minMm":0.25,"maxMm":0.25}),
    );
    assert_eq!(layers["regularLayers"], 3);
    near(&layers["regularMm"], 0.25);
    let one = check("layer_schedule", json!({"heightMm":0.24}));
    assert_eq!(one["regularLayers"], 0);
    let step = check("stair_step", json!({"slopeDeg":60}));
    near(&step["normalErrorBoundMm"], 0.1);
    let angle = check("overhang", json!({"fromVerticalDeg":45,"lineWidthMm":0.4}));
    near(&angle["supportedPercent"], 50.);
    near(&angle["maxFromVerticalDeg"], 45.);
    let bridge = check("bridge_layout", json!({"maxPitchMm":0.4}));
    assert_eq!(bridge["strands"], 30);
    near(&bridge["pathMm"], 840.);
    let triangular = check(
        "acceleration_time",
        json!({"distanceMm":10,"accelerationMmS2":1000}),
    );
    near(&triangular["seconds"], 0.2);
    let trapezoid = check(
        "acceleration_time",
        json!({"distanceMm":100,"accelerationMmS2":1000}),
    );
    near(&trapezoid["seconds"], 0.7);
}

#[test]
fn resin_exposure_and_motion() {
    let screen = check("resin_pixel", json!({}));
    near(&screen["pitchMicrons"][1], 35.);
    near(&screen["minFeatureMm"][0], 0.105);
    let cure = check("resin_cure", json!({"targetDepthMm":0.12,"exposureS":1}));
    near(&cure["depthMm"], 0.);
    near(&cure["targetExposureS"], 1.5 * std::f64::consts::E);
    let cycle = check("resin_cycle", json!({"layers":6,"retractMmS":5}));
    near(&cycle["totalS"], 150. + 2.5 + 6. + 36.);
}
