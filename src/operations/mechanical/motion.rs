use super::*;

pub(super) const TOOLS: &[Calculation] = &[
    calculation!(
        "four_bar",
        "Solve both planar four-bar closures at one crank angle. Crank pivot at the origin and rocker pivot on +X. Angles counterclockwise from +X. No collision checks.",
        [
            ground: "groundMm" Positive = 100,
            crank: "crankMm" Positive = 30,
            coupler: "couplerMm" Positive = 90,
            rocker: "rockerMm" Positive = 50,
            angle: "crankDeg" Signed = 60,
        ],
        {
            let (sn, cs) = angle.to_radians().sin_cos();
            let (x, y) = (crank*cs, crank*sn);
            let gap = (x-ground).hypot(y);
            if gap == 0.0 || gap > rocker+coupler || gap < (rocker-coupler).abs() {
                return Err("no isolated linkage closure at this crank angle".into());
            }
            let base = y.atan2(x-ground);
            let cosine = (gap*gap + rocker*rocker - coupler*coupler)/(2.0*gap*rocker);
            let delta = cosine.clamp(-1.0,1.0).acos();
            let (a, b) = (base+delta, base-delta);
            Ok(json!({
                "crankXMm": x, "crankYMm": y,
                "jointAXMm": ground+rocker*a.cos(), "jointAYMm": rocker*a.sin(),
                "jointBXMm": ground+rocker*b.cos(), "jointBYMm": rocker*b.sin(),
                "rockerADeg": a.to_degrees().rem_euclid(360.0),
                "rockerBDeg": b.to_degrees().rem_euclid(360.0)
            }))
        }
    ),
    calculation!(
        "slider_crank",
        "Evaluate an inline slider-crank at a crank angle from outer dead center. Displacement and velocity are positive toward the crank. Rod must exceed crank radius.",
        [
            crank: "crankRadiusMm" Positive = 20,
            rod: "rodLengthMm" Positive = 80,
            angle: "crankDeg" Signed = 90,
            rpm: "crankRpm" Signed = 60,
        ],
        {
            if rod <= crank {
                return Err("rodLengthMm must exceed crankRadiusMm for nonsingular rotation".into());
            }
            let (sn, cs) = angle.to_radians().sin_cos();
            let y = crank*sn;
            let reach = ((rod-y)*(rod+y)).sqrt();
            let velocity = TAU*rpm/60.0*y*(1.0+crank*cs/reach);
            Ok(json!({
                "strokeMm": 2.0*crank, "positionFromPivotMm": crank*cs+reach,
                "displacementMm": crank*(1.0-cs)+y*y/(rod+reach),
                "velocityMmPerS": velocity, "rodInclinationDeg": y.atan2(reach).to_degrees()
            }))
        }
    ),
    calculation!(
        "cycloidal_cam",
        "Sample cycloidal cam follower rise, velocity and acceleration at constant rotation speed. Angle is measured from start of rise. Ideal translating follower.",
        [
            h: "liftMm" Positive = 12,
            rise: "riseDeg" Sweep = 120,
            angle: "angleIntoRiseDeg" Nonnegative = 60,
            rpm: "camRpm" Positive = 30,
        ],
        {
            if angle > rise {
                return Err("require angleIntoRiseDeg <= riseDeg <= 360".into());
            }
            let t = rise/(6.0*rpm);
            let u = angle/rise;
            let (sn, cs) = (TAU*u).sin_cos();
            Ok(json!({
                "durationS": t, "displacementMm": h*(u-sn/TAU),
                "velocityMmPerS": h*(1.0-cs)/t, "accelerationMmPerS2": TAU*h*sn/(t*t),
                "peakVelocityMmPerS": 2.0*h/t, "peakAccelerationMmPerS2": TAU*h/(t*t)
            }))
        }
    ),
    calculation!(
        "scissor_lift",
        "Size a frictionless single X-stage with a horizontal actuator changing base width. Link length is end to end, angle is measured from horizontal.",
        [
            length: "linkLengthMm" Positive = 400,
            angle: "linkAngleDeg" Acute = 30,
            load: "verticalLoadN" Positive = 1000,
            speed: "liftSpeedMmPerS" Nonnegative = 5,
        ],
        {
            let (sn, cs) = angle.to_radians().sin_cos();
            Ok(json!({
                "heightMm": length*sn, "widthMm": length*cs,
                "actuatorForceN": load*cs/sn, "closingSpeedMmPerS": speed*sn/cs,
                "idealPowerW": load*speed/1000.0
            }))
        }
    ),
    calculation!(
        "wedge_lift",
        "Find horizontal push force and travel for a wedge raising a guided vertical load. Coulomb friction on wedge top and base, ideal vertical guide.",
        [
            angle: "slopeDeg" Acute = 10,
            height: "liftMm" Positive = 5,
            load: "loadN" Positive = 800,
            top: "topFriction" Nonnegative = 0.1,
            base: "baseFriction" Nonnegative = 0.08,
        ],
        {
            let t = angle.to_radians().tan();
            if t*top >= 1.0 {
                return Err("slope and upper friction angles must sum to less than 90 degrees".into());
            }
            let push = load*((t+top)/(1.0-t*top)+base);
            Ok(json!({
                "pushForceN": push, "travelMm": height/t, "efficiency": load*t/push,
                "selfLocking": (t-top)/(1.0+t*top) < base
            }))
        }
    ),
    calculation!(
        "linear_move",
        "Plan a symmetric rest-to-rest move under speed and acceleration limits. Trapezoidal or triangular velocity profile with instantaneous acceleration changes.",
        [
            distance: "distanceMm" Positive = 100,
            limit: "maxSpeedMmPerS" Positive = 50,
            acceleration: "accelerationMmPerS2" Positive = 100,
        ],
        {
            let triangle_peak = (distance*acceleration).sqrt();
            let peak = triangle_peak.min(limit);
            let ramp = peak/acceleration;
            let coast = if triangle_peak <= limit {0.0} else {distance/peak-ramp};
            Ok(json!({
                "profile": if coast > 0.0 {"trapezoidal"} else {"triangular"},
                "peakSpeedMmPerS": peak, "rampTimeS": ramp, "cruiseTimeS": coast,
                "durationS": 2.0*ramp + coast, "rampDistanceMm": peak*ramp/2.0
            }))
        }
    ),
    calculation!(
        "flywheel",
        "Estimate inertia and mass of a uniform solid disc for an energy exchange between two speeds. No existing inertia, losses, strength or balance allowance.",
        [
            energy: "energySwingJ" Positive = 12,
            low: "minRpm" Nonnegative = 500,
            high: "maxRpm" Positive = 600,
            radius: "radiusMm" Positive = 100,
        ],
        {
            if high <= low {
                return Err("maxRpm must exceed minRpm".into());
            }
            let inertia = 2.0*energy/((TAU/60.0).powi(2)*(high-low)*(high+low));
            Ok(json!({
                "inertiaKgM2": inertia, "discMassKg": 2.0*inertia/(radius/1000.0).powi(2),
                "peakRimSpeedMPerS": TAU*radius*high/60000.0
            }))
        }
    ),
    calculation!(
        "geneva_indexer",
        "Size a single-pin external Geneva drive. Ideal radial slots, tangent engagement, constant driver speed. Slot radii refer to the pin center before clearance.",
        [
            slots: "slotCount" Integer(3) = 6,
            c: "centerDistanceMm" Positive = 50,
            rpm: "driverRpm" Positive = 20,
        ],
        {
            let pin = c*(PI/slots).sin();
            let cycle = 60.0/rpm;
            let fraction = 0.5-1.0/slots;
            Ok(json!({
                "indexDeg": 360.0/slots, "crankRadiusMm": pin, "minSlotRadiusMm": c-pin,
                "entryRadiusMm": c*(PI/slots).cos(), "driverEngagedDeg": 360.0*fraction,
                "indexTimeS": cycle*fraction, "dwellTimeS": cycle*(1.0-fraction)
            }))
        }
    ),
];
