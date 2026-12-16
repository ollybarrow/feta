use super::*;
use std::f64::consts::FRAC_PI_4;

pub(super) fn specs() -> Vec<Value> {
    vec![
        spec("print_flow_limit","Find the FDM speed ceiling and flow headroom for a rounded bead at a requested tool speed.", &[
            positive("lineWidthMm",0.45),positive("layerMm",0.2),positive("maxFlowMm3S",12.),positive("speedMmS",100.)]),
        spec("print_extrusion_length","Convert deposited path length into filament feed, volume and weight using a rounded bead and a flow multiplier.", &[
            positive("lineWidthMm",0.45),positive("layerMm",0.2),positive("pathMm",1200.),positive("filamentMm",1.75),positive("densityGcm3",1.24),positive("multiplier",1.)]),
        spec("print_spool_remaining","Estimate remaining filament length and complete jobs after subtracting spool tare and a material reserve.", &[
            positive("grossG",650.),nonnegative("tareG",210.),nonnegative("reserveG",15.),positive("filamentMm",1.75),positive("densityGcm3",1.24),positive("jobG",80.)]),
        spec("print_extruder_steps","Calibrate extruder steps per mm from a commanded feed and measured filament travel. Also returns the inverse rotation-distance scale.", &[
            positive("stepsPerMm",415.),positive("commandedMm",100.),positive("measuredMm",96.)]),
        spec("print_flow_calibration","Calculate a first-pass flow multiplier and spread from repeated wall-thickness measurements at a known multiplier.", &[
            positive("multiplier",1.),positive("targetMm",0.9),measurements("measuredMm",&[0.94,0.92,0.93])]),
        spec("print_axis_calibration","Fit measured = scale × nominal + offset for one axis. Invert the fit for a desired length and report RMS error and extrapolation.", &[
            measurements("nominalMm",&[10.,30.,50.]),measurements("measuredMm",&[10.08,30.04,50.]),positive("targetMm",40.)]),
        spec("print_shrink_compensation","Compute independent X, Y and Z CAD dimensions from target sizes and signed shrink percentages. Negative values mean expansion.", &[
            positive("xMm",70.),positive("yMm",32.),positive("zMm",8.),range("xPercent",0.5,-99.,99.),range("yPercent",0.5,-99.,99.),range("zPercent",0.1,-99.,99.)]),
        spec("print_fit_allowance","Size a hole for a given CAD shaft diameter, minimum diametral gap, signed as-printed biases and symmetric diameter tolerances.", &[
            positive("shaftMm",8.),nonnegative("minGapMm",0.2),range("shaftBiasMm",0.04,-100.,100.),range("holeBiasMm",-0.08,-100.,100.),nonnegative("shaftToleranceMm",0.05),nonnegative("holeToleranceMm",0.05)]),
    ]
}

pub(super) fn calculate(op: &str, a: &Value) -> Result<Value, Fault> {
    let n = |k: &str| a[k].as_f64().unwrap();
    let values = |k: &str| {
        a[k].as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect::<Vec<_>>()
    };
    let mean = |xs: &[f64]| xs.iter().sum::<f64>() / xs.len() as f64;
    let filament_area = || FRAC_PI_4 * n("filamentMm").powi(2);
    Ok(match op {
        "print_flow_limit" => {
            let area = bead(n("lineWidthMm"), n("layerMm"))?;
            let flow = area * n("speedMmS");
            json!({"areaMm2":area,"maxSpeedMmS":n("maxFlowMm3S")/area,"requiredFlowMm3S":flow,
                "headroomMm3S":n("maxFlowMm3S")-flow,"withinLimit":flow<=n("maxFlowMm3S")})
        }
        "print_extrusion_length" => {
            let volume = bead(n("lineWidthMm"), n("layerMm"))? * n("pathMm") * n("multiplier");
            json!({"feedMm":volume/filament_area(),"volumeMm3":volume,"massG":volume*n("densityGcm3")/1000.})
        }
        "print_spool_remaining" => {
            let net = n("grossG") - n("tareG");
            if net < 0. {
                return Err("tareG exceeds grossG".into());
            }
            let usable = (net - n("reserveG")).max(0.);
            let jobs = (usable / n("jobG")).floor() as u64;
            json!({"filamentG":net,"lengthM":net/n("densityGcm3")/filament_area(),"usableG":usable,
                "completeJobs":jobs,"unusedG":net-jobs as f64*n("jobG")})
        }
        "print_extruder_steps" => {
            let scale = n("commandedMm") / n("measuredMm");
            json!({"stepsPerMm":n("stepsPerMm")*scale,"rotationDistanceScale":1./scale,"errorMm":n("measuredMm")-n("commandedMm")})
        }
        "print_flow_calibration" => {
            let xs = values("measuredMm");
            let avg = mean(&xs);
            let variance =
                xs.iter().map(|x| (x - avg).powi(2)).sum::<f64>() / (xs.len() - 1) as f64;
            json!({"meanMm":avg,"sampleStdDevMm":variance.sqrt(),"multiplier":n("multiplier")*n("targetMm")/avg})
        }
        "print_axis_calibration" => {
            let (x, y) = (values("nominalMm"), values("measuredMm"));
            if x.len() != y.len() {
                return Err("pair each nominal length with one measurement".into());
            }
            let (xm, ym) = (mean(&x), mean(&y));
            let ss = x.iter().map(|v| (v - xm).powi(2)).sum::<f64>();
            if ss < 1e-12 {
                return Err("use at least two distinct nominal lengths".into());
            }
            let scale = x
                .iter()
                .zip(&y)
                .map(|(x, y)| (x - xm) * (y - ym))
                .sum::<f64>()
                / ss;
            if scale < 1e-9 {
                return Err("measured lengths must increase with nominal length".into());
            }
            let offset = ym - scale * xm;
            let cad = (n("targetMm") - offset) / scale;
            if cad <= 0. {
                return Err("target is below the calibration offset".into());
            }
            let mse = x
                .iter()
                .zip(&y)
                .map(|(x, y)| (scale * x + offset - y).powi(2))
                .sum::<f64>()
                / x.len() as f64;
            json!({"scale":scale,"offsetMm":offset,"rmsErrorMm":mse.sqrt(),"cadMm":cad,
                "extrapolated":x.iter().all(|&v|cad<v)||x.iter().all(|&v|cad>v)})
        }
        "print_shrink_compensation" => {
            let scale = ["xPercent", "yPercent", "zPercent"].map(|k| 1. / (1. - n(k) / 100.));
            json!({"scaleXYZ":scale,"cadMm":[n("xMm")*scale[0],n("yMm")*scale[1],n("zMm")*scale[2]]})
        }
        "print_fit_allowance" => {
            let shaft = n("shaftMm") + n("shaftBiasMm");
            let spread = n("shaftToleranceMm") + n("holeToleranceMm");
            let hole = shaft + spread + n("minGapMm") - n("holeBiasMm");
            if shaft <= n("shaftToleranceMm") || hole <= 0. {
                return Err("diameters must stay positive across the tolerance interval".into());
            }
            json!({"holeCadMm":hole,"expectedGapMm":spread+n("minGapMm"),"gapRangeMm":[n("minGapMm"),n("minGapMm")+2.*spread]})
        }
        _ => return Err("unknown material calculation".into()),
    })
}
