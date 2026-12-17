use super::{json, Fault, Value, PI};
use crate::session::Session;

pub(super) fn bend(a: &Value) -> Result<Value, Fault> {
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

pub(super) fn laser(a: &Value) -> Result<Value, Fault> {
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
