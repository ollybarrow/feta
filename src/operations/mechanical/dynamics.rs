use super::*;

pub(super) const TOOLS: &[Calculation] = &[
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
