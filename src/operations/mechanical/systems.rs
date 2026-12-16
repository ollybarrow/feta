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
    calculation!(
        "vibration_isolation",
        "Estimate harmonic force transmission and displacement of a single mass on a linear spring and viscous damper. Fixed base, steady state, positive damping.",
        [
            mass: "massKg" Positive = 8,
            k: "stiffnessNPerMm" Positive = 20,
            zeta: "dampingRatio" Positive = 0.1,
            frequency: "excitationHz" Nonnegative = 20,
            force: "forceAmplitudeN" Positive = 50,
        ],
        {
            let natural = (1000.0*k/mass).sqrt()/TAU;
            let r = frequency/natural;
            let damping = 2.0*zeta*r;
            let dynamic = (1.0-r*r).hypot(damping);
            let transmission = 1.0_f64.hypot(damping)/dynamic;
            Ok(json!({
                "naturalHz": natural, "frequencyRatio": r, "forceTransmissibility": transmission,
                "transmittedAmplitudeN": force*transmission, "displacementAmplitudeMm": force/(k*dynamic)
            }))
        }
    ),
    calculation!(
        "rotor_balance",
        "Balance two eccentric masses in one plane using an added mass. Angles counterclockwise from +X. Static balance only, no couple or flexible rotor effects.",
        [
            m1: "massAG" Positive = 10,
            r1: "radiusAMm" Positive = 20,
            a1: "angleADeg" Signed = 0,
            m2: "massBG" Positive = 15,
            r2: "radiusBMm" Positive = 20,
            a2: "angleBDeg" Signed = 90,
            radius: "correctionRadiusMm" Positive = 30,
            rpm: "speedRpm" Nonnegative = 3000,
        ],
        {
            let (s1,c1) = a1.to_radians().sin_cos();
            let (s2,c2) = a2.to_radians().sin_cos();
            let x = m1*r1*c1 + m2*r2*c2;
            let y = m1*r1*s1 + m2*r2*s2;
            let u = x.hypot(y);
            let balanced = u <= 1e-12*(m1*r1+m2*r2);
            let angle = if balanced {0.0} else {(-y).atan2(-x).to_degrees().rem_euclid(360.0)};
            Ok(json!({
                "unbalanceGMm": u, "rotatingForceN": u*1e-6*(rpm*TAU/60.0).powi(2),
                "correctionMassG": if balanced {0.0} else {u/radius}, "correctionAngleDeg": angle
            }))
        }
    ),
    calculation!(
        "wheel_drive",
        "Estimate total uphill traction and equal torque per powered wheel at given speed and acceleration. Constant rolling resistance, no drag, wheel inertia, slip or drivetrain loss.",
        [
            mass: "totalMassKg" Positive = 40,
            radius: "wheelRadiusMm" Positive = 80,
            wheels: "poweredWheels" Integer(1) = 2,
            grade: "uphillGradePercent" Nonnegative = 10,
            rolling: "rollingCoefficient" Nonnegative = 0.02,
            speed: "speedMPerS" Nonnegative = 1,
            acceleration: "accelerationMPerS2" Nonnegative = 0.2,
        ],
        {
            let (sn, cs) = (grade/100.0).atan().sin_cos();
            let force = mass*(acceleration+9.80665*(sn+rolling*cs));
            Ok(json!({
                "tractionN": force, "torquePerWheelNm": force*radius/(1000.0*wheels),
                "wheelRpm": 60000.0*speed/(TAU*radius), "totalPowerW": force*speed
            }))
        }
    ),
];
