use super::{near, solve};
use serde_json::json;
use std::f64::consts::PI;

#[test]
fn stresses_ratings_and_joint_separation() {
    let shaft = solve("mech_shaft_torsion", json!({"boreMm":0,"torqueNm":-20}));
    near(&shaft, "maxShearMPa", 40.0 / PI);
    near(
        &shaft,
        "twistDeg",
        (-20.0 * 250.0 / (80.0 * 5000.0 * PI)).to_degrees(),
    );
    near(
        &solve("mech_column_buckling", json!({})),
        "criticalLoadN",
        PI * PI * 1000.0 / 3.0,
    );
    near(
        &solve("mech_compression_spring", json!({})),
        "rateNPerMm",
        79000.0 * 16.0 / (64.0 * 4096.0),
    );
    near(
        &solve("mech_bearing_life", json!({})),
        "l10Hours",
        512e6 / 90000.0,
    );
    let contact = solve(
        "mech_hertz_contact",
        json!({
            "sphereModulusGPa":200,"flatModulusGPa":200,"spherePoisson":0,"flatPoisson":0
        }),
    );
    near(&contact, "effectiveModulusGPa", 100.0);
    near(&contact, "contactRadiusMm", 0.0045_f64.cbrt());
    let joint = solve("mech_bolted_joint", json!({}));
    near(&joint, "separationLoadN", 8000.0);
    near(&joint, "remainingClampN", 4500.0);
    let separated = solve("mech_bolted_joint", json!({"externalTensionN":9000}));
    near(&separated, "boltLoadN", 9000.0);
    near(&separated, "remainingClampN", 0.0);
    near(
        &solve("mech_fillet_weld", json!({})),
        "throatAreaMm2",
        120.0 * 2.0_f64.sqrt(),
    );
    near(
        &solve("mech_goodman_fatigue", json!({})),
        "goodmanUtilization",
        0.35,
    );
}

#[test]
fn thermal_fluid_and_rotating_machine_units() {
    near(
        &solve("mech_tube_pressure", json!({})),
        "innerHoopMPa",
        122.0 / 11.0,
    );
    let hot = solve(
        "mech_thermal_fit",
        json!({"hubDeltaK":0, "shaftDeltaK":200}),
    );
    assert_eq!(hot["fit"], "interference");
    near(&hot, "minClearanceMm", 20.0 - 19.99 * 1.0024);
    let fit = solve(
        "mech_press_fit",
        json!({"hubModulusGPa":210,"hubPoisson":0.3}),
    );
    near(&fit, "contactPressureMPa", 210.0 * 3.0 / 8.0);
    near(
        &solve("mech_hydraulic_cylinder", json!({})),
        "mechanicalPowerW",
        485.0,
    );
    let flow = solve("mech_pipe_loss", json!({"flowLPerMin":1}));
    assert_eq!(flow["regime"], "laminar");
    // Hagen-Poiseuille, with Q in cubic metres per second.
    near(
        &flow,
        "pressureDropPa",
        128.0 * 0.001 * 5.0 / (60000.0 * PI * 0.012_f64.powi(4)),
    );
    assert_eq!(solve("mech_pipe_loss", json!({}))["regime"], "turbulent");
    let mount = solve("mech_vibration_isolation", json!({"excitationHz":0}));
    near(&mount, "displacementAmplitudeMm", 2.5);
    near(&mount, "forceTransmissibility", 1.0);
    let rotor = solve("mech_rotor_balance", json!({"massBG":10,"angleBDeg":180}));
    near(&rotor, "correctionMassG", 0.0);
    near(
        &solve(
            "mech_wheel_drive",
            json!({"uphillGradePercent":0,"rollingCoefficient":0}),
        ),
        "torquePerWheelNm",
        0.32,
    );
}
