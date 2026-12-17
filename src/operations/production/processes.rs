mod sheet;

use super::{count, dimension, number, spec, Fault};
use serde_json::{json, Value};
use std::f64::consts::PI;

pub(super) fn descriptors() -> Vec<Value> {
    vec![
        spec("cnc_milling",
            "Estimate RPM, feed, removal rate and idealised roughing time for a flat-bottom rounded pocket. Screen cutter fit, depth, chip load and spindle/feed limits.",
            json!({
                "lengthMm":dimension(),"widthMm":dimension(),"depthMm":dimension(),"cornerRadiusMm":number(0.,1e6),
                "toolDiameterMm":dimension(),"fluteLengthMm":dimension(),"flutes":count(128),
                "stepDownMm":dimension(),"stepOverMm":dimension(),"chipLoadMm":dimension(),
                "surfaceSpeedMMin":number(0.001,1e6),"maxRpm":number(1.,1e7),"maxFeedMmMin":number(0.001,1e8)
            }),
            json!({"lengthMm":60,"widthMm":40,"depthMm":8,"cornerRadiusMm":6,
                "toolDiameterMm":10,"fluteLengthMm":22,"flutes":3,
                "stepDownMm":2,"stepOverMm":4,"chipLoadMm":0.04,"surfaceSpeedMMin":150,
                "maxRpm":12000,"maxFeedMmMin":2500})),
        spec("sheet_metal_bend",
            "Develop a flat blank from virtual-sharp outside flange dimensions and signed changes of direction. Returns neutral-axis allowances, deductions, bend stations and an editable blank.",
            json!({
                "flangesMm":{"type":"array","minItems":2,"maxItems":65,"items":dimension()},
                "bendsDeg":{"type":"array","minItems":1,"maxItems":64,"items":number(-175.,175.)},
                "widthMm":dimension(),"thicknessMm":dimension(),"insideRadiusMm":number(0.,1e6),
                "kFactor":number(0.,1.)
            }),json!({"flangesMm":[20,80,20],"bendsDeg":[90,90],"widthMm":50,"thicknessMm":2,"insideRadiusMm":3,"kFactor":0.4})),
        spec("laser_cut_plan",
            "Nest rectangular plates with round holes using a uniform grid. Returns kerf-compensated centre paths, placement coordinates and estimated cut time in mm and seconds. Hole triples are [x,y,diameter] from the lower left.",
            json!({
                "lengthMm":dimension(),"widthMm":dimension(),"sheetLengthMm":dimension(),"sheetWidthMm":dimension(),
                "holesMm":{"type":"array","maxItems":32,"items":{"type":"array","minItems":3,"maxItems":3,"items":dimension()}},
                "kerfMm":number(0.,100.),"gapMm":number(0.,1e6),"marginMm":number(0.,1e6),"copies":count(512),
                "speedMmS":number(0.001,1e6),"pierceS":number(0.,3600.)
            }),
            json!({"lengthMm":80,"widthMm":40,"sheetLengthMm":300,"sheetWidthMm":200,
                "holesMm":[[10,20,5],[70,20,5]],"kerfMm":0.2,"gapMm":1,"marginMm":2,"copies":6,"speedMmS":25,"pierceS":0.4})),
        spec("injection_moulding",
            "Size a mould cavity for isotropic shrinkage and estimate projected clamp force. Screen draft and flow length against supplied material and machine limits. Pressure is in the cavity.",
            json!({
                "partSizeMm":{"type":"array","minItems":3,"maxItems":3,"items":dimension()},
                "shrinkPercent":number(0.,50.),"cavities":count(256),"partProjectedAreaMm2":number(0.0001,1e12),
                "runnerAreaMm2":number(0.,1e12),"pressureMPa":number(0.001,1e5),
                "safetyFactor":number(1.,100.),"availableClampKN":number(0.001,1e12),
                "draftDeg":number(0.,80.),"minDraftDeg":number(0.,80.),
                "wallMm":dimension(),"flowLengthMm":dimension(),"maxFlowRatio":number(0.01,1e6)
            }),
            json!({"partSizeMm":[80,20,50],"shrinkPercent":1.5,"cavities":2,"partProjectedAreaMm2":4000,
                "runnerAreaMm2":250,"pressureMPa":35,"safetyFactor":1.15,"availableClampKN":450,
                "draftDeg":1.5,"minDraftDeg":1,"wallMm":2,"flowLengthMm":90,"maxFlowRatio":120})),
    ]
}

pub(super) fn calculate(op: &str, a: &Value) -> Result<Value, Fault> {
    match op {
        "cnc_milling" => milling(a),
        "sheet_metal_bend" => sheet::bend(a),
        "laser_cut_plan" => sheet::laser(a),
        "injection_moulding" => mould(a),
        _ => Err("unknown process".into()),
    }
}

fn milling(a: &Value) -> Result<Value, Fault> {
    let n = |k: &str| a[k].as_f64().unwrap();
    let (l, w, h, r) = (
        n("lengthMm"),
        n("widthMm"),
        n("depthMm"),
        n("cornerRadiusMm"),
    );
    if 2. * r > l.min(w) {
        return Err("pocket corner radius exceeds the shorter half-span".into());
    }
    let (d, dz, step) = (n("toolDiameterMm"), n("stepDownMm"), n("stepOverMm"));
    let mut issues = Vec::new();
    if d > l.min(w) {
        issues.push("cutter_does_not_fit");
    }
    if d > 2. * r {
        issues.push("internal_radius_too_small");
    }
    if h > n("fluteLengthMm") {
        issues.push("insufficient_flute_length");
    }
    if step > d {
        issues.push("stepover_exceeds_cutter");
    }
    let requested = n("surfaceSpeedMMin") * 1000. / (PI * d);
    let rpm = requested.min(n("maxRpm"));
    let feed = rpm * n("chipLoadMm") * n("flutes");
    if feed > n("maxFeedMmMin") {
        issues.push("feed_limit");
    }
    let area = l * w - (4. - PI) * r * r;
    let layers = (h / dz).ceil() as u64;
    let average_depth = h / layers as f64;
    let rate = average_depth * step * feed;
    Ok(json!({"pass":issues.is_empty(),"issues":issues,"rpm":rpm,
        "spindleLimited":requested>rpm,"achievedSurfaceSpeedMMin":rpm*PI*d/1000.,
        "feedMmMin":feed,"minCornerRadiusMm":d/2.,"depthPasses":layers,
        "averageStepDownMm":average_depth,"removedMm3":area*h,
        "idealRateMm3Min":rate,"idealMinutes":area*h/rate,
        "assumption":"Constant radial engagement and feed. Excludes entry, links, finish, acceleration, machine power and fixturing."}))
}

fn mould(a: &Value) -> Result<Value, Fault> {
    let n = |k: &str| a[k].as_f64().unwrap();
    let size: [f64; 3] = serde_json::from_value(a["partSizeMm"].clone())?;
    if n("partProjectedAreaMm2") > size[0] * size[2] * (1. + 1e-9) {
        return Err("projected area exceeds the XZ part envelope".into());
    }
    let scale = 1. / (1. - n("shrinkPercent") / 100.);
    let area = n("partProjectedAreaMm2") * n("cavities") * scale * scale + n("runnerAreaMm2");
    let clamp = n("pressureMPa") * area * n("safetyFactor") / 1000.;
    let ratio = n("flowLengthMm") / n("wallMm");
    let draft_per_side = size[1] * n("draftDeg").to_radians().tan();
    let mut issues = Vec::new();
    if ratio > n("maxFlowRatio") {
        issues.push("flow_ratio");
    }
    if n("draftDeg") < n("minDraftDeg") {
        issues.push("draft");
    }
    if draft_per_side * 2. >= size[0].min(size[2]) {
        issues.push("draft_closes_section");
    }
    if clamp > n("availableClampKN") {
        issues.push("clamp_capacity");
    }
    Ok(
        json!({"pass":issues.is_empty(),"issues":issues,"cavitySizeMm":size.map(|s|s*scale),
        "draftPerSideMm":draft_per_side,"flowRatio":ratio,"totalProjectedAreaMm2":area,"requiredClampKN":clamp,
        "clampMarginKN":n("availableClampKN")-clamp,
        "assumption":"Pull along Y. The projected area is for one cooled part. Runner area is the total at mould size. Uniform cavity pressure and isotropic shrinkage."}),
    )
}
