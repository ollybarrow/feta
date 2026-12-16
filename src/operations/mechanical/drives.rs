use super::*;

pub(super) const TOOLS: &[Calculation] = &[
    calculation!(
        "spur_pair",
        "Size an external spur gear pair with standard addendum and no profile shift. Signed output speed reverses, torque is a lossless magnitude.",
        [
            m: "moduleMm" Positive = 2,
            z1: "driverTeeth" Integer(3) = 20,
            z2: "drivenTeeth" Integer(3) = 60,
            speed: "driverRpm" Signed = 900,
            torque: "inputTorqueNm" Nonnegative = 5,
            pressure: "pressureAngleDeg" Acute = 20,
        ],
        {
            let ratio = z2 / z1;
            let force = 2000.0 * torque / (m * z1);
            Ok(json!({
                "driverPitchDiameterMm": m*z1, "drivenPitchDiameterMm": m*z2,
                "driverOutsideMm": m*(z1+2.0), "drivenOutsideMm": m*(z2+2.0),
                "centerDistanceMm": m*(z1+z2)/2.0,
                "ratio": ratio, "outputRpm": -speed/ratio, "outputTorqueNm": torque*ratio,
                "tangentialForceN": force, "radialForceN": force*pressure.to_radians().tan()
            }))
        }
    ),
    calculation!(
        "planetary_stage",
        "Check equal planet spacing and phasing of a simple fixed-ring stage. Standard unshifted gears, sun input and carrier output. No tooth interference analysis.",
        [
            m: "moduleMm" Positive = 1.5,
            sun: "sunTeeth" Integer(3) = 24,
            planet: "planetTeeth" Integer(3) = 18,
            count: "planetCount" Integer(2) = 3,
            speed: "sunRpm" Signed = 700,
        ],
        {
            let ring = sun + 2.0*planet;
            let ratio = 1.0 + ring/sun;
            let orbit = m*(sun+planet)/2.0;
            let gap = 2.0*orbit*(PI/count).sin() - m*(planet+2.0);
            Ok(json!({
                "ringTeeth": ring as u64, "ringPitchDiameterMm": m*ring, "orbitRadiusMm": orbit,
                "ratio": ratio, "carrierRpm": speed/ratio,
                "phasingCompatible": (sun+ring)%count == 0.0, "planetTipGapMm": gap
            }))
        }
    ),
    calculation!(
        "rack_pinion",
        "Convert pinion turns and speed to signed rack travel and speed, plus ideal rack thrust magnitude. Assumes no backlash or friction.",
        [
            m: "moduleMm" Positive = 1,
            z: "pinionTeeth" Integer(3) = 20,
            turns: "turns" Signed = 2,
            rpm: "pinionRpm" Signed = 60,
            torque: "torqueNm" Nonnegative = 1,
        ],
        {
            let d = m*z;
            Ok(json!({
                "pitchDiameterMm": d, "travelPerTurnMm": PI*d, "travelMm": PI*d*turns,
                "rackSpeedMmPerS": PI*d*rpm/60.0, "thrustN": 2000.0*torque/d
            }))
        }
    ),
    calculation!(
        "open_belt",
        "Compute exact open flat-belt pitch length, tangent spans, pulley wrap and driven speed. No slip, stretch or idler.",
        [
            d1: "driverPitchDiameterMm" Positive = 60,
            d2: "drivenPitchDiameterMm" Positive = 120,
            c: "centerDistanceMm" Positive = 240,
            rpm: "driverRpm" Signed = 1200,
        ],
        {
            if c <= (d1+d2)/2.0 {
                return Err("centerDistanceMm must separate both pulley pitch circles".into());
            }
            let a = ((d2-d1)/(2.0*c)).asin();
            let span = c*a.cos();
            let length = 2.0*span + (d1+d2)*PI/2.0 + (d2-d1)*a;
            Ok(json!({
                "pitchLengthMm": length, "spanMm": span,
                "driverWrapDeg": (PI-2.0*a).to_degrees(), "drivenWrapDeg": (PI+2.0*a).to_degrees(),
                "drivenRpm": rpm*d1/d2, "beltSpeedMPerS": PI*d1*rpm.abs()/60000.0
            }))
        }
    ),
    calculation!(
        "roller_chain",
        "Estimate two sprocket chain length by the standard second-order pitch approximation. Round up to even links and estimate corrected centers. Verify slack and tooth clearance separately.",
        [
            pitch: "pitchMm" Positive = 12.7,
            z1: "driverTeeth" Integer(3) = 16,
            z2: "drivenTeeth" Integer(3) = 48,
            c: "centerDistanceMm" Positive = 400,
        ],
        {
            let d1 = pitch/(PI/z1).sin();
            let d2 = pitch/(PI/z2).sin();
            if c <= (d1+d2)/2.0 {
                return Err("sprocket pitch circles must be separated".into());
            }
            let x = c/pitch;
            let k = ((z2-z1)/TAU).powi(2);
            let estimate = 2.0*x + (z1+z2)/2.0 + k/x;
            let links = 2.0*(estimate/2.0).ceil();
            if links > 9_007_199_254_740_992.0 {
                return Err("link count exceeds exact integer range".into());
            }
            let u = links - (z1+z2)/2.0;
            let adjusted = pitch*(u+(u*u-8.0*k).sqrt())/4.0;
            Ok(json!({
                "driverPitchDiameterMm": d1, "drivenPitchDiameterMm": d2, "estimatedLinks": estimate,
                "evenLinks": links as u64, "chainLengthMm": links*pitch, "adjustedCenterMm": adjusted
            }))
        }
    ),
    calculation!(
        "lead_screw",
        "Estimate square-thread screw lifting and lowering torque with Coulomb friction. Negative lowering torque means braking is needed. Excludes collar friction.",
        [
            d: "meanDiameterMm" Positive = 12,
            lead: "leadMm" Positive = 3,
            f: "axialLoadN" Positive = 500,
            mu: "threadFriction" Nonnegative = 0.15,
        ],
        {
            let t = lead/(PI*d);
            if mu*t >= 1.0 {
                return Err("lead and friction angles must sum to less than 90 degrees".into());
            }
            let factor = (mu+t)/(1.0-mu*t);
            let moment = f*d/2000.0;
            Ok(json!({
                "leadAngleDeg": t.atan().to_degrees(), "raisingTorqueNm": moment*factor,
                "loweringTorqueNm": moment*(mu-t)/(1.0+mu*t),
                "selfLocking": mu > t, "raisingEfficiency": t/factor
            }))
        }
    ),
    calculation!(
        "disc_clutch",
        "Estimate dry annular clutch torque capacity and peak contact pressure under uniform wear. Clamp force acts at each active friction interface.",
        [
            ri: "innerRadiusMm" Positive = 25,
            ro: "outerRadiusMm" Positive = 45,
            force: "clampForceN" Positive = 500,
            mu: "frictionCoefficient" Nonnegative = 0.3,
            n: "interfaceCount" Integer(1) = 2,
        ],
        {
            if ri >= ro {
                return Err("outerRadiusMm must exceed innerRadiusMm".into());
            }
            let mean = (ri+ro)/2.0;
            Ok(json!({
                "effectiveRadiusMm": mean, "capacityNm": mu*force*n*mean/1000.0,
                "peakPressureMPa": force/(TAU*ri*(ro-ri))
            }))
        }
    ),
    calculation!(
        "parallel_key",
        "Check one rectangular shaft key in shear and face bearing. Assumes uniform pressure on half the key height and full effective length.",
        [
            d: "shaftDiameterMm" Positive = 20,
            w: "keyWidthMm" Positive = 6,
            h: "keyHeightMm" Positive = 6,
            l: "engagedLengthMm" Positive = 22,
            torque: "torqueNm" Positive = 10,
            shear: "allowableShearMPa" Positive = 50,
            bearing: "allowableBearingMPa" Positive = 100,
        ],
        {
            if w >= d || h >= d {
                return Err("key width and height must be smaller than shaft diameter".into());
            }
            let f = 2000.0*torque/d;
            let required = (f/(w*shear)).max(2.0*f/(h*bearing));
            Ok(json!({
                "tangentialForceN": f, "shearMPa": f/(w*l), "bearingMPa": 2.0*f/(h*l),
                "requiredLengthMm": required, "withinAllowables": l >= required
            }))
        }
    ),
];
