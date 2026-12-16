use super::*;
use std::f64::consts::{FRAC_PI_4, TAU};

pub(super) fn specs() -> Vec<Value> {
    vec![
        spec("print_wall_paths","Fit an integer number of touching, rounded extrusion lines to a wall. Solve the width that preserves cross-sectional area.", &[
            positive("wallMm",1.6),positive("lineWidthMm",0.45),positive("layerMm",0.2)]),
        spec("print_layer_schedule","Choose a whole layer count and evenly redistribute height after a fixed first layer, respecting regular layer limits.", &[
            positive("heightMm",20.05),positive("firstMm",0.24),positive("preferredMm",0.2),positive("minMm",0.1),positive("maxMm",0.28)]),
        spec("print_stair_step","Estimate the upper bound on normal cusp error at a surface angle measured from the horizontal build plate.", &[
            range("slopeDeg",45.,0.000001,89.999999),positive("layerMm",0.2),positive("toleranceMm",0.08)]),
        spec("print_overhang","Check how much line width remains over the preceding layer on an incline measured from vertical. Estimate the limiting angle for the requested support.", &[
            positive("lineWidthMm",0.45),positive("layerMm",0.2),range("fromVerticalDeg",50.,0.,89.999999),range("minSupportedPercent",50.,0.000001,100.)]),
        spec("print_bridge_layout","Lay parallel free strands across a rectangular gap with equal transverse pitches, round cross-sections and anchors on both ends.", &[
            positive("spanMm",24.),positive("widthMm",12.),positive("maxPitchMm",0.45),positive("strandDiameterMm",0.4),nonnegative("anchorMm",2.)]),
        spec("print_infill_spacing","Convert rectilinear volumetric infill percentage into centre spacing for one family of parallel lines per layer.", &[
            positive("lineWidthMm",0.45),positive("layerMm",0.2),range("infillPercent",20.,0.01,100.)]),
        spec("print_brim","Estimate rounded rectangular outer brim path length, footprint and material from a part envelope and loop count.", &[
            positive("widthMm",40.),positive("depthMm",25.),positive("lineWidthMm",0.48),positive("layerMm",0.22),nonnegative("gapMm",0.1),count("loops",8,1,1000)]),
        spec("print_acceleration_time","Find duration, peak speed and cruise distance for an isolated rest-to-rest move with equal constant acceleration and braking.", &[
            positive("distanceMm",50.),positive("speedMmS",200.),positive("accelerationMmS2",1500.)]),
    ]
}

pub(super) fn calculate(op: &str, a: &Value) -> Result<Value, Fault> {
    let n = |k: &str| a[k].as_f64().unwrap();
    let area = || bead(n("lineWidthMm"), n("layerMm"));
    Ok(match op {
        "print_wall_paths" => {
            let h = n("layerMm");
            let wall = n("wallMm");
            let correction = (1. - FRAC_PI_4) * h;
            let spacing = area()? / h;
            if wall < h {
                return Err("wallMm must accommodate at least one round line".into());
            }
            let paths = ((wall - correction) / spacing)
                .round()
                .max(1.)
                .min(((wall - correction) / (FRAC_PI_4 * h)).floor().max(1.));
            let pitch = (wall - correction) / paths;
            json!({"paths":paths as u64,"spacingMm":pitch,"adjustedWidthMm":pitch+correction,"nominalWallMm":paths*spacing+correction})
        }
        "print_layer_schedule" => {
            let rest = n("heightMm") - n("firstMm");
            let (min, max) = (n("minMm"), n("maxMm"));
            if rest < 0. || min > max {
                return Err("first layer exceeds total height or layer limits are reversed".into());
            }
            if rest == 0. {
                return Ok(json!({"layers":1,"firstMm":n("firstMm"),"regularLayers":0}));
            }
            let lo = (rest / max - 1e-9).ceil().max(1.);
            let hi = (rest / min + 1e-9).floor();
            if hi < lo {
                return Err("no whole number of regular layers fits these limits".into());
            }
            let regular = (rest / n("preferredMm")).round().clamp(lo, hi);
            json!({"layers":regular as u64+1,"firstMm":n("firstMm"),"regularLayers":regular as u64,"regularMm":rest/regular})
        }
        "print_stair_step" => {
            let slope = n("slopeDeg").to_radians();
            let bound = n("layerMm") * slope.cos();
            json!({"normalErrorBoundMm":bound,"treadMm":n("layerMm")/slope.tan(),"maxLayerMm":n("toleranceMm")/slope.cos(),"withinTolerance":bound<=n("toleranceMm")})
        }
        "print_overhang" => {
            let h = n("layerMm");
            let width = n("lineWidthMm");
            let step = h * n("fromVerticalDeg").to_radians().tan();
            let supported = (1. - step / width).max(0.) * 100.;
            let limit = (width * (1. - n("minSupportedPercent") / 100.) / h)
                .atan()
                .to_degrees();
            json!({"offsetMm":step,"supportedPercent":supported,"maxFromVerticalDeg":limit,"meetsSupport":supported>=n("minSupportedPercent")})
        }
        "print_bridge_layout" => {
            let strands = (n("widthMm") / n("maxPitchMm")).ceil();
            let pitch = n("widthMm") / strands;
            let path = (n("spanMm") + 2. * n("anchorMm")) * strands;
            json!({"strands":strands as u64,"pitchMm":pitch,"firstCentreMm":pitch/2.,"pathMm":path,
                "volumeMm3":FRAC_PI_4*n("strandDiameterMm").powi(2)*path})
        }
        "print_infill_spacing" => {
            let pitch = area()? / n("layerMm") * 100. / n("infillPercent");
            json!({"pitchMm":pitch,"clearGapMm":(pitch-n("lineWidthMm")).max(0.),"pathMmPerCm2":100./pitch})
        }
        "print_brim" => {
            let loops = n("loops");
            let reach = loops * n("lineWidthMm");
            let perimeter = 2. * (n("widthMm") + n("depthMm"));
            // Sum the perimeter of the centreline of each offset loop.
            let path = loops * (perimeter + TAU * (n("gapMm") + reach / 2.));
            let offset = n("gapMm") + reach;
            json!({"pathMm":path,"volumeMm3":path*area()?,"brimWidthMm":reach,
                "footprintMm":[n("widthMm")+2.*offset,n("depthMm")+2.*offset]})
        }
        "print_acceleration_time" => {
            let acc = n("accelerationMmS2");
            let length = n("distanceMm");
            let speed = n("speedMmS");
            let peak = speed.min((length * acc).sqrt());
            let cruise = if peak < speed {
                0.
            } else {
                (length - peak * peak / acc).max(0.)
            };
            json!({"peakMmS":peak,"cruiseMm":cruise,"seconds":2.*peak/acc+cruise/peak,"reachesSpeed":peak==speed})
        }
        _ => return Err("unknown deposition calculation".into()),
    })
}
