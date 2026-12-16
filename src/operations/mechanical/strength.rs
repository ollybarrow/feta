use super::*;

pub(super) const TOOLS: &[Calculation] = &[
    calculation!(
        "shaft_torsion",
        "Check uniform round shaft shear stress and elastic twist under pure torque. Set bore to zero for a solid shaft. No stress concentration allowance.",
        [
            d: "outerDiameterMm" Positive = 20,
            b: "boreMm" Nonnegative = 10,
            l: "lengthMm" Positive = 250,
            g: "shearModulusGPa" Positive = 80,
            t: "torqueNm" Signed = 20,
        ],
        {
            if b >= d {
                return Err("boreMm must be smaller than outerDiameterMm".into());
            }
            let j = PI*(d-b)*(d+b)*(d*d+b*b)/32.0;
            Ok(json!({
                "polarMomentMm4": j, "maxShearMPa": 500.0*t.abs()*d/j,
                "twistDeg": (t*l/(g*j)).to_degrees(), "stiffnessNmPerRad": g*j/l
            }))
        }
    ),
    calculation!(
        "column_buckling",
        "Estimate Euler elastic buckling of a slender solid rectangular column about its weak axis. Same effective length factor on both axes. Check elastic validity separately.",
        [
            w: "widthMm" Positive = 20,
            h: "depthMm" Positive = 10,
            l: "lengthMm" Positive = 1000,
            k: "effectiveLengthFactor" Positive = 1,
            e: "youngModulusGPa" Positive = 200,
            load: "compressionN" Positive = 500,
        ],
        {
            let area = w*h;
            let radius = w.min(h)/12.0_f64.sqrt();
            let slenderness = k*l/radius;
            let stress = 1000.0*e*(PI/slenderness).powi(2);
            Ok(json!({
                "weakMomentMm4": area*radius*radius, "slenderness": slenderness,
                "criticalStressMPa": stress, "criticalLoadN": stress*area,
                "criticalToAppliedRatio": stress*area/load
            }))
        }
    ),
    calculation!(
        "compression_spring",
        "Estimate close-coiled round-wire spring rate, deflection and Wahl-corrected shear at load. Small helix angle, spring index from 4 to 12. Verify bind and buckling separately.",
        [
            d: "wireDiameterMm" Positive = 2,
            mean: "meanCoilDiameterMm" Positive = 16,
            n: "activeCoils" Positive = 8,
            g: "shearModulusGPa" Positive = 79,
            force: "loadN" Nonnegative = 20,
        ],
        {
            let index = mean/d;
            if !(4.0..=12.0).contains(&index) {
                return Err("mean coil diameter must be 4 to 12 wire diameters".into());
            }
            let rate = 1000.0*g*d/(8.0*index.powi(3)*n);
            let factor = (4.0*index-1.0)/(4.0*index-4.0)+0.615/index;
            Ok(json!({
                "springIndex": index, "rateNPerMm": rate, "deflectionMm": force/rate,
                "wahlFactor": factor, "maxShearMPa": factor*8.0*force*index/(PI*d*d)
            }))
        }
    ),
    calculation!(
        "bearing_life",
        "Estimate basic ball bearing L10 rating life at constant speed and equivalent dynamic load (90% survival convention). No lubrication, contamination or reliability corrections.",
        [
            c: "dynamicRatingN" Positive = 8000,
            p: "equivalentLoadN" Positive = 1000,
            rpm: "speedRpm" Positive = 1500,
        ],
        {
            let life = (c/p).powi(3);
            Ok(json!({"l10MillionRevolutions": life, "l10Hours": life*1e6/(60.0*rpm)}))
        }
    ),
    calculation!(
        "hertz_contact",
        "Estimate frictionless elastic Hertz contact of a sphere on a thick flat. Valid for a small contact patch in homogeneous, isotropic materials.",
        [
            radius: "sphereRadiusMm" Positive = 12,
            load: "normalLoadN" Positive = 50,
            e1: "sphereModulusGPa" Positive = 210,
            v1: "spherePoisson" Poisson = 0.3,
            e2: "flatModulusGPa" Positive = 70,
            v2: "flatPoisson" Poisson = 0.33,
        ],
        {
            let effective = 1.0/((1.0-v1*v1)/e1 + (1.0-v2*v2)/e2);
            let patch = (3.0*load*radius/(4000.0*effective)).cbrt();
            Ok(json!({
                "effectiveModulusGPa": effective, "contactRadiusMm": patch,
                "peakPressureMPa": 3.0*load/(TAU*patch*patch),
                "approachMm": patch*patch/radius, "patchToSphereRadius": patch/radius
            }))
        }
    ),
    calculation!(
        "bolted_joint",
        "Estimate load sharing, separation and tensile stress in one axially preloaded joint. Linear bolt and member stiffness, centered load and no prying.",
        [
            preload: "preloadN" Positive = 6000,
            load: "externalTensionN" Nonnegative = 2000,
            kb: "boltStiffnessNPerMm" Positive = 150000,
            km: "memberStiffnessNPerMm" Positive = 450000,
            area: "tensileAreaMm2" Positive = 20.1,
            proof: "proofStressMPa" Positive = 600,
        ],
        {
            let share = kb/(kb+km);
            let separation = preload*(1.0+kb/km);
            let bolt = if load >= separation {load} else {preload + share*load};
            Ok(json!({
                "boltLoadFractionBeforeSeparation": share, "separationLoadN": separation,
                "clampReleased": load >= separation, "boltLoadN": bolt,
                "remainingClampN": bolt-load, "boltStressMPa": bolt/area,
                "proofLoadRatio": proof*area/bolt
            }))
        }
    ),
    calculation!(
        "fillet_weld",
        "Check average direct shear on 45-degree equal-leg fillet weld throats. Use total effective weld length. No eccentricity, bending or code factors.",
        [
            leg: "legMm" Positive = 4,
            l: "effectiveLengthMm" Positive = 60,
            load: "directShearN" Positive = 8000,
            limit: "allowableShearMPa" Positive = 80,
        ],
        {
            let throat = leg/std::f64::consts::SQRT_2;
            let area = throat*l;
            Ok(json!({
                "throatMm": throat, "throatAreaMm2": area, "averageShearMPa": load/area,
                "requiredLengthMm": load/(limit*throat), "withinAllowable": load <= limit*area
            }))
        }
    ),
    calculation!(
        "goodman_fatigue",
        "Screen a uniaxial stress cycle with the modified Goodman line for nonnegative mean stress. Supply corrected endurance limit and local stresses. Check yielding separately.",
        [
            low: "minStressMPa" Signed = -30,
            high: "maxStressMPa" Signed = 90,
            endurance: "enduranceLimitMPa" Positive = 200,
            ultimate: "ultimateStrengthMPa" Positive = 600,
        ],
        {
            if high <= low || high+low < 0.0 {
                return Err("require a nonzero stress range with nonnegative mean".into());
            }
            if endurance > ultimate {
                return Err("endurance limit cannot exceed ultimate strength".into());
            }
            let mean = (high+low)/2.0;
            let amplitude = (high-low)/2.0;
            let usage = amplitude/endurance + mean/ultimate;
            Ok(json!({
                "meanStressMPa": mean, "alternatingStressMPa": amplitude,
                "goodmanUtilization": usage, "goodmanFactor": 1.0/usage
            }))
        }
    ),
];
