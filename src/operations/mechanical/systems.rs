use super::*;

pub(super) const TOOLS: &[Calculation] = &[
    calculation!(
        "tube_pressure",
        "Calculate Lamé stresses away from the ends of a thick closed cylindrical tube. Uniform internal gauge pressure, zero external pressure. Elastic stresses only.",
        [
            bore: "innerDiameterMm" Positive = 50,
            od: "outerDiameterMm" Positive = 60,
            p: "gaugePressureMPa" Positive = 2,
        ],
        {
            if od <= bore {
                return Err("outerDiameterMm must exceed innerDiameterMm".into());
            }
            let axial = p*bore*bore/((od-bore)*(od+bore));
            Ok(json!({
                "innerHoopMPa": p+2.0*axial, "outerHoopMPa": 2.0*axial,
                "innerRadialMPa": -p, "axialMPa": axial,
                "innerVonMisesMPa": 3.0_f64.sqrt()*(p+axial)
            }))
        }
    ),
    calculation!(
        "thermal_fit",
        "Recalculate worst-case diametral clearance from independent bore and shaft limits and temperature changes. Constant linear expansion coefficients in ppm per kelvin, freely expanding parts.",
        [
            lo_h: "minBoreMm" Positive = 20,
            hi_h: "maxBoreMm" Positive = 20.02,
            lo_s: "minShaftMm" Positive = 19.98,
            hi_s: "maxShaftMm" Positive = 19.99,
            alpha_h: "hubPpmPerK" Signed = 23,
            alpha_s: "shaftPpmPerK" Signed = 12,
            dt_h: "hubDeltaK" Signed = 40,
            dt_s: "shaftDeltaK" Signed = 60,
        ],
        {
            if lo_h > hi_h || lo_s > hi_s {
                return Err("minimum dimensions cannot exceed maximum dimensions".into());
            }
            let hub = 1.0+alpha_h*dt_h/1e6;
            let shaft = 1.0+alpha_s*dt_s/1e6;
            if hub <= 0.0 || shaft <= 0.0 {
                return Err("thermal scale factors must be positive".into());
            }
            let low = lo_h*hub-hi_s*shaft;
            let high = hi_h*hub-lo_s*shaft;
            Ok(json!({
                "minClearanceMm": low, "maxClearanceMm": high,
                "fit": if low > 0.0 {"clearance"} else if high < 0.0 {"interference"} else {"transitionOrLine"}
            }))
        }
    ),
    calculation!(
        "press_fit",
        "Estimate elastic press-fit pressure and friction torque for a solid shaft and thick hub under plane stress. Small diametral interference, uniform pressure and no yielding.",
        [
            d: "nominalDiameterMm" Positive = 20,
            od: "hubOuterDiameterMm" Positive = 40,
            delta: "diametralInterferenceMm" Positive = 0.02,
            l: "engagementMm" Positive = 15,
            eh: "hubModulusGPa" Positive = 70,
            vh: "hubPoisson" Poisson = 0.33,
            es: "shaftModulusGPa" Positive = 210,
            vs: "shaftPoisson" Poisson = 0.3,
            mu: "frictionCoefficient" Nonnegative = 0.15,
        ],
        {
            if od <= d || delta >= d {
                return Err("require diametralInterferenceMm < nominalDiameterMm < hubOuterDiameterMm".into());
            }
            let ratio = (od*od+d*d)/((od-d)*(od+d));
            let compliance = (ratio+vh)/eh + (1.0-vs)/es;
            let p = 1000.0*delta/(d*compliance);
            let friction = mu*p*PI*d*l;
            Ok(json!({
                "contactPressureMPa": p, "hubBoreHoopMPa": p*ratio,
                "axialSlipForceN": friction, "slipTorqueNm": friction*d/2000.0
            }))
        }
    ),
    calculation!(
        "hydraulic_cylinder",
        "Estimate double-acting cylinder extension force, speed and return flow with rod-side back pressure. No seal friction, compressibility or leakage.",
        [
            d: "boreMm" Positive = 40,
            rod: "rodDiameterMm" Positive = 20,
            p: "capPressureMPa" Nonnegative = 5,
            back: "rodPressureMPa" Nonnegative = 0.2,
            q: "inletLPerMin" Positive = 6,
            stroke: "strokeMm" Positive = 150,
        ],
        {
            if rod >= d {
                return Err("rodDiameterMm must be smaller than boreMm".into());
            }
            let cap = PI*d*d/4.0;
            let annulus = PI*(d-rod)*(d+rod)/4.0;
            let speed = q*1e6/(60.0*cap);
            let force = p*cap-back*annulus;
            Ok(json!({
                "netExtensionForceN": force, "extensionSpeedMmPerS": speed,
                "strokeTimeS": stroke/speed, "returnLPerMin": q*annulus/cap,
                "mechanicalPowerW": force*speed/1000.0
            }))
        }
    ),
    calculation!(
        "pipe_loss",
        "Estimate Darcy-Weisbach loss in a full, straight round pipe with developed incompressible flow. Laminar or turbulent Haaland approximation, no fittings or transitional flow.",
        [
            d: "boreMm" Positive = 12,
            l: "lengthM" Positive = 5,
            roughness: "roughnessMm" Nonnegative = 0.01,
            q: "flowLPerMin" Positive = 10,
            rho: "densityKgPerM3" Positive = 1000,
            mu: "dynamicViscosityPaS" Positive = 0.001,
        ],
        {
            let relative = roughness/d;
            if relative > 0.05 {
                return Err("relative roughness must not exceed 0.05".into());
            }
            let diameter = d/1000.0;
            let speed = 4.0*q/(60000.0*PI*diameter*diameter);
            let re = rho*speed*diameter/mu;
            let factor = if re < 2300.0 {
                64.0/re
            } else if (4000.0..=1e8).contains(&re) {
                (-1.8*((relative/3.7).powf(1.11)+6.9/re).log10()).powi(-2)
            } else {
                return Err("Reynolds number must be below 2300 or in 4000 to 100000000".into());
            };
            Ok(json!({
                "regime": if re < 2300.0 {"laminar"} else {"turbulent"},
                "reynolds": re, "speedMPerS": speed, "darcyFrictionFactor": factor,
                "pressureDropPa": factor*l*rho*speed*speed/(2.0*diameter)
            }))
        }
    ),
];
