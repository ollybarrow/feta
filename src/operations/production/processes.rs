use super::{count, dimension, number, spec, Fault};
use crate::session::Session;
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
        "sheet_metal_bend" => bend(a),
        "laser_cut_plan" => laser(a),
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

fn bend(a: &Value) -> Result<Value, Fault> {
    let n = |k: &str| a[k].as_f64().unwrap();
    let lengths: Vec<f64> = serde_json::from_value(a["flangesMm"].clone())?;
    let angles: Vec<f64> = serde_json::from_value(a["bendsDeg"].clone())?;
    if lengths.len() != angles.len() + 1 {
        return Err("supply one more flange than bend".into());
    }
    let (r, t, w) = (n("insideRadiusMm"), n("thicknessMm"), n("widthMm"));
    let neutral = r + n("kFactor") * t;
    if neutral == 0. {
        return Err("neutral radius must be positive".into());
    }
    let mut straight = lengths;
    let mut bends = Vec::new();
    let mut station = 0.;
    for (i, &angle) in angles.iter().enumerate() {
        if angle == 0. {
            return Err("bend angles must be nonzero".into());
        }
        let radians = angle.abs().to_radians();
        let setback = (r + t) * (radians / 2.).tan();
        let allowance = radians * neutral;
        straight[i] -= setback;
        straight[i + 1] -= setback;
        station += straight[i];
        bends.push(
            json!({"degrees":angle,"outsideSetbackMm":setback,"allowanceMm":allowance,
            "deductionMm":2.*setback-allowance,"centerMm":station+allowance/2.,
            "tangentRangeMm":[station,station+allowance]}),
        );
        station += allowance;
    }
    let invalid: Vec<_> = straight
        .iter()
        .enumerate()
        .filter_map(|(i, x)| (*x < 0.).then_some(i + 1))
        .collect();
    if !invalid.is_empty() {
        return Ok(
            json!({"pass":false,"issues":["overlapping_setbacks"],"shortFlanges":invalid,"straightMm":straight}),
        );
    }
    let length = station + straight.last().unwrap();
    let scene = json!({"version":1,"name":"Developed blank","parts":[
        {"name":"blank","shape":{"type":"box","center":[length/2000.,t/2000.,w/2000.],"size":[length/1000.,t/1000.,w/1000.]}}
    ]});
    Session::default().load(serde_json::from_value(scene.clone())?)?;
    Ok(
        json!({"pass":true,"issues":[],"straightMm":straight,"bends":bends,"blankLengthMm":length,
        "blankWidthMm":w,"blankAreaMm2":w*length,"scene":scene,
        "assumption":"Constant thickness, inside radius and neutral-axis factor. Check springback, tooling clearance and minimum flange separately."}),
    )
}

fn laser(a: &Value) -> Result<Value, Fault> {
    let n = |k: &str| a[k].as_f64().unwrap();
    let (l, w) = (n("lengthMm"), n("widthMm"));
    let (sl, sw) = (n("sheetLengthMm"), n("sheetWidthMm"));
    let (k, g, m) = (n("kerfMm"), n("gapMm"), n("marginMm"));
    let copies = a["copies"].as_u64().unwrap();
    let holes: Vec<[f64; 3]> = serde_json::from_value(a["holesMm"].clone())?;
    let mut issues = Vec::new();
    // Gap and margin refer to *finished* edges. Reserve room for each full
    // kerf outside the retained part. This is not common-line cutting.
    if g < 2. * k && copies > 1 {
        issues.push("gap_below_two_kerfs");
    }
    if m < k {
        issues.push("margin_below_kerf");
    }
    for (i, &[x, y, d]) in holes.iter().enumerate() {
        let r = d / 2.;
        if d <= k {
            issues.push("hole_no_larger_than_kerf");
            break;
        }
        if x.min(l - x).min(y.min(w - y)) <= r {
            issues.push("hole_reaches_edge");
            break;
        }
        if holes[..i]
            .iter()
            .any(|[u, v, b]| (u - x).hypot(v - y) <= r + b / 2.)
        {
            issues.push("touching_or_overlapping_holes");
            break;
        }
    }
    if !issues.is_empty() {
        return Ok(json!({"pass":false,"issues":issues}));
    }
    let grid = |x: f64, y: f64| -> Result<_, Fault> {
        let cols = ((sl - 2. * m + g) / (x + g)).floor().max(0.) as u64;
        let rows = ((sw - 2. * m + g) / (y + g)).floor().max(0.) as u64;
        let slots = cols.checked_mul(rows).ok_or("nest exceeds grid limit")?;
        Ok((cols, rows, slots))
    };
    let plain = grid(l, w)?;
    let turned = grid(w, l)?;
    let rotate = turned.2 > plain.2;
    let (x, y, (columns, rows, capacity)) = if rotate {
        (w, l, turned)
    } else {
        (l, w, plain)
    };
    if capacity < copies {
        return Ok(
            json!({"pass":false,"issues":["sheet_capacity"],"capacity":capacity,"unplaced":copies-capacity}),
        );
    }
    let placements: Vec<_> = (0..copies)
        .map(|i| {
            [
                m + (i % columns) as f64 * (x + g),
                m + (i / columns) as f64 * (y + g),
            ]
        })
        .collect();
    let circles: Vec<_> = holes
        .iter()
        .map(|&[u, v, d]| {
            let [cx, cy] = if rotate { [w - v, u] } else { [u, v] };
            [cx, cy, (d - k) / 2.]
        })
        .collect();
    let outside = 2. * (x + y + 2. * k);
    let inside = holes.iter().map(|p| PI * (p[2] - k)).sum::<f64>();
    let retained = l * w - holes.iter().map(|p| PI * (p[2] / 2.).powi(2)).sum::<f64>();
    let path = (outside + inside) * copies as f64;
    let pierces = copies * (1 + holes.len() as u64);
    Ok(
        json!({"pass":true,"issues":[],"columns":columns,"rows":rows,"capacity":capacity,
        "rotationDeg":if rotate {90} else {0},"originsMm":placements,
        "localPath":{"circleXYRadiusMm":circles,"outerMinMm":[-k/2.,-k/2.],"outerMaxMm":[x+k/2.,y+k/2.]},
        "cutLengthMm":path,"pierces":pierces,"seconds":path/n("speedMmS")+pierces as f64*n("pierceS"),
        "materialUtilisation":retained*copies as f64/(sl*sw),
        "assumption":"Uniform rotation. Square outer offsets and circular hole paths relative to each origin. Excludes lead-ins, corner slowdown and travel."}),
    )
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
