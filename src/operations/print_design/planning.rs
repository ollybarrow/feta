use super::*;

pub(super) fn specs() -> Vec<Value> {
    vec![
        spec("print_bed_layout","Fit a centred rectangular grid with part gaps and bed margins. Compare both uniform orientations and return placement centres from the bed corner.", &[
            positive("bedWidthMm",220.),positive("bedDepthMm",220.),positive("widthMm",60.),positive("depthMm",40.),
            nonnegative("marginMm",5.),nonnegative("gapMm",4.),count("copies",8,1,1024)]),
        spec("print_purge","Estimate two-material purge waste with direction-specific flush volumes, transition counts and densities of incoming material.", &[
            count("changesToA",30,0,1000000),count("changesToB",31,0,1000000),
            nonnegative("toAMm3",140.),nonnegative("toBMm3",250.),positive("densityAGcm3",1.24),positive("densityBGcm3",1.27)]),
        spec("print_resin_pixel","Find resin LCD pixel pitch, minimum feature size at a chosen pixel count and aspect ratio.", &[
            positive("widthMm",143.36),positive("depthMm",89.6),count("pixelsX",4096,1,100000),count("pixelsY",2560,1,100000),count("minPixels",3,1,1000)]),
        spec("print_resin_cure","Estimate cure depth from a measured Jacobs working curve and solve exposure time for a target depth. Use resin-specific critical dose and penetration depth.", &[
            positive("penetrationMm",0.12),positive("criticalMjCm2",6.),positive("irradianceMwCm2",4.),positive("exposureS",2.5),positive("targetDepthMm",0.07)]),
        spec("print_resin_cycle","Estimate resin print duration from base and regular exposures, rest per layer and constant-speed lift and retract cycles.", &[
            count("layers",500,1,1000000),count("baseLayers",5,0,1000000),positive("baseExposureS",30.),positive("exposureS",2.5),
            nonnegative("restS",1.),positive("liftMm",5.),positive("liftMmS",1.),positive("retractMmS",3.)]),
        spec("print_batch_cost","Estimate expected batch and unit cost for a target number of accepted parts, charging material, machine time and energy for every attempt plus one setup.", &[
            count("parts",12,1,1000000),range("yieldPercent",95.,0.000001,100.),nonnegative("gramsPerPart",38.),nonnegative("pricePerKg",25.),
            positive("minutesPerPart",75.),nonnegative("machinePerHour",1.2),nonnegative("watts",120.),nonnegative("pricePerKwh",0.25),nonnegative("setupCost",5.)]),
        spec("print_temperature_tower","Map temperature bands to one-based slicer layers and Z intervals above a fixed number of base layers. Returns a test plan only.", &[
            range("startC",225.,0.,600.),range("stepC",-5.,-100.,100.),count("bands",6,2,100),count("baseLayers",4,0,10000),
            count("layersPerBand",40,1,10000),positive("layerMm",0.2)]),
    ]
}

fn layout(a: &Value) -> Result<Value, Fault> {
    let n = |k: &str| a[k].as_f64().unwrap();
    let (bw, bd) = (n("bedWidthMm"), n("bedDepthMm"));
    let (w, d) = (n("widthMm"), n("depthMm"));
    let (m, gap) = (n("marginMm"), n("gapMm"));
    let fit = |bed: f64, size: f64| ((bed - 2. * m + gap) / (size + gap)).floor().max(0.) as u64;
    let grid = |w: f64, d: f64| -> Result<_, Fault> {
        let cols = fit(bw, w);
        let rows = fit(bd, d);
        let capacity = cols.checked_mul(rows).ok_or("grid too large")?;
        Ok((cols, rows, capacity))
    };
    let normal = grid(w, d)?;
    let turned = grid(d, w)?;
    let rotate = turned.2 > normal.2;
    let (w, d, (columns, rows, capacity)) = if rotate {
        (d, w, turned)
    } else {
        (w, d, normal)
    };
    let copies = a["copies"].as_u64().unwrap();
    let placed = copies.min(capacity);
    let mut centres = Vec::new();
    // Partition a partial last row evenly around the bed centre as well.
    for i in 0..placed {
        let row = i / columns;
        let count = columns.min(placed - row * columns);
        let x = bw / 2. + ((i % columns) as f64 - (count - 1) as f64 / 2.) * (w + gap);
        let y = bd / 2. + (row as f64 - (placed.div_ceil(columns) - 1) as f64 / 2.) * (d + gap);
        centres.push([x, y]);
    }
    Ok(
        json!({"rotationDeg":if rotate {90} else {0},"columns":columns,"rows":rows,"capacity":capacity,
        "unplaced":copies-placed,"centresMm":centres,"capacityByRotation":[normal.2,turned.2]}),
    )
}

pub(super) fn calculate(op: &str, a: &Value) -> Result<Value, Fault> {
    let n = |k: &str| a[k].as_f64().unwrap();
    Ok(match op {
        "print_bed_layout" => layout(a)?,
        "print_purge" => {
            let va = n("changesToA") * n("toAMm3");
            let vb = n("changesToB") * n("toBMm3");
            let ma = va * n("densityAGcm3") / 1000.;
            let mb = vb * n("densityBGcm3") / 1000.;
            json!({"purgeMm3":va+vb,"massG":ma+mb,"massAG":ma,"massBG":mb})
        }
        "print_resin_pixel" => {
            let (x, y) = (n("widthMm") / n("pixelsX"), n("depthMm") / n("pixelsY"));
            json!({"pitchMicrons":[1000.*x,1000.*y],"minFeatureMm":[x*n("minPixels"),y*n("minPixels")],"pixelAspect":x/y})
        }
        "print_resin_cure" => {
            let dp = n("penetrationMm");
            let critical = n("criticalMjCm2");
            let power = n("irradianceMwCm2");
            let dose = power * n("exposureS");
            let target = (n("targetDepthMm") / dp).exp() * critical / power;
            if !target.is_finite() {
                return Err("target depth exceeds working curve range".into());
            }
            json!({"doseMjCm2":dose,"aboveThreshold":dose>critical,"depthMm":(dp*(dose/critical).ln()).max(0.),"targetExposureS":target})
        }
        "print_resin_cycle" => {
            let (layers, base) = (n("layers"), n("baseLayers"));
            if base > layers {
                return Err("baseLayers cannot exceed layers".into());
            }
            let light = base * n("baseExposureS") + (layers - base) * n("exposureS");
            let motion = layers * n("liftMm") * (1. / n("liftMmS") + 1. / n("retractMmS"));
            let rest = layers * n("restS");
            json!({"exposureS":light,"motionS":motion,"restS":rest,"totalS":light+motion+rest})
        }
        "print_batch_cost" => {
            let attempts = n("parts") * 100. / n("yieldPercent");
            let hours = attempts * n("minutesPerPart") / 60.;
            let kwh = hours * n("watts") / 1000.;
            let material = attempts * n("gramsPerPart") * n("pricePerKg") / 1000.;
            let machine = hours * n("machinePerHour");
            let energy = kwh * n("pricePerKwh");
            let total = material + machine + energy + n("setupCost");
            json!({"attemptsExpected":attempts,"machineHours":hours,"kwh":kwh,"materialCost":material,
                "machineCost":machine,"energyCost":energy,"setupCost":n("setupCost"),"totalCost":total,"costPerPart":total/n("parts")})
        }
        "print_temperature_tower" => {
            let mut bands = Vec::new();
            let per = n("layersPerBand") as u32;
            if n("stepC") == 0. {
                return Err("stepC must change the temperature".into());
            }
            for i in 0..n("bands") as u32 {
                let t = n("startC") + n("stepC") * f64::from(i);
                if !(0.0..=600.).contains(&t) {
                    return Err("temperature series exceeds 0..600 C".into());
                }
                let base = n("baseLayers") as u32 + i * per;
                bands.push(
                    json!({"temperatureC":t,"firstLayer":base+1,"lastLayer":base+per,
                     "zMm":[f64::from(base)*n("layerMm"),f64::from(base+per)*n("layerMm")]}),
                );
            }
            json!({"bands":bands,"heightMm":(n("baseLayers")+f64::from(per)*n("bands"))*n("layerMm")})
        }
        _ => return Err("unknown print plan".into()),
    })
}
