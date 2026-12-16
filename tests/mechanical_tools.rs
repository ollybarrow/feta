use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::f64::consts::{PI, TAU};

fn example(name: &str, patch: Value) -> Value {
    let tool = run(
        &mut Session::default(),
        "discover_tools",
        json!({"name":name}),
    )
    .unwrap();
    let mut args = tool["tool"]["inputSchema"]["examples"][0].clone();
    for (key, value) in patch.as_object().unwrap() {
        assert!(args.get(key).is_some(), "{name} {key}");
        args[key] = value.clone();
    }
    args
}

fn solve(name: &str, patch: Value) -> Value {
    let mut session = Session::default();
    let result =
        run(&mut session, name, example(name, patch)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    assert_eq!(session.revision, 0);
    result
}

fn near(result: &Value, key: &str, expected: f64) {
    let value = result[key].as_f64().unwrap();
    assert!(
        (value - expected).abs() < 1e-9 * expected.abs().max(1.0),
        "{key} expected {expected}, got {value} in {result}"
    );
}

#[test]
fn transmission_geometry_power_and_friction() {
    let gears = solve("mech_spur_pair", json!({}));
    near(&gears, "centerDistanceMm", 80.0);
    near(&gears, "outputRpm", -300.0);
    near(&gears, "outputTorqueNm", 15.0);
    let stage = solve("mech_planetary_stage", json!({"planetCount":5}));
    near(&stage, "carrierRpm", 200.0);
    assert_eq!(stage["phasingCompatible"], false);
    near(&solve("mech_rack_pinion", json!({})), "travelMm", 40.0 * PI);

    let belt = solve("mech_open_belt", json!({"driverPitchDiameterMm":120}));
    near(&belt, "pitchLengthMm", 480.0 + 120.0 * PI);
    let chain = solve(
        "mech_roller_chain",
        json!({"pitchMm":10,"drivenTeeth":16,"centerDistanceMm":405}),
    );
    assert_eq!(chain["evenLinks"], 98);
    near(&chain, "adjustedCenterMm", 410.0);

    let screw = solve("mech_lead_screw", json!({"threadFriction":0}));
    near(&screw, "raisingTorqueNm", 1.5 / TAU);
    near(&screw, "loweringTorqueNm", -1.5 / TAU);
    assert_eq!(screw["selfLocking"], false);
    near(&solve("mech_disc_clutch", json!({})), "capacityNm", 10.5);
    let key = solve("mech_parallel_key", json!({"engagedLengthMm":3}));
    assert_eq!(key["withinAllowables"], false);
    near(&key, "requiredLengthMm", 10.0 / 3.0);
}

#[test]
fn mechanisms_preserve_geometry_and_work() {
    let links = solve("mech_four_bar", json!({}));
    for branch in ["A", "B"] {
        let x = links[format!("joint{branch}XMm")].as_f64().unwrap();
        let y = links[format!("joint{branch}YMm")].as_f64().unwrap();
        assert!(((x - 100.0).hypot(y) - 50.0).abs() < 1e-9);
        assert!(((x - 15.0).hypot(y - 15.0 * 3.0_f64.sqrt()) - 90.0).abs() < 1e-9);
    }
    near(
        &solve("mech_slider_crank", json!({})),
        "velocityMmPerS",
        40.0 * PI,
    );
    let cam = solve("mech_cycloidal_cam", json!({}));
    near(&cam, "displacementMm", 6.0);
    near(&cam, "velocityMmPerS", 36.0);
    near(&cam, "accelerationMmPerS2", 0.0);
    near(
        &solve("mech_scissor_lift", json!({})),
        "actuatorForceN",
        1000.0 * 3.0_f64.sqrt(),
    );
    let wedge = solve(
        "mech_wedge_lift",
        json!({"slopeDeg":45,"topFriction":0,"baseFriction":0}),
    );
    near(&wedge, "pushForceN", 800.0);
    near(&wedge, "efficiency", 1.0);
    near(&solve("mech_linear_move", json!({})), "durationS", 2.5);
    let short = solve("mech_linear_move", json!({"distanceMm":1}));
    assert_eq!(short["profile"], "triangular");
    near(&short, "durationS", 0.2);
    let wheel = solve("mech_flywheel", json!({"minRpm":0,"maxRpm":60}));
    near(&wheel, "inertiaKgM2", 24.0 / TAU.powi(2));
    let drive = solve("mech_geneva_indexer", json!({}));
    near(&drive, "crankRadiusMm", 25.0);
    near(&drive, "indexTimeS", 1.0);
    near(&drive, "dwellTimeS", 2.0);
}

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

#[test]
fn reject_invalid_dimensions_unsupported_regimes_and_overflow() {
    for (name, patch) in [
        ("mech_spur_pair", json!({"driverTeeth":2})),
        ("mech_open_belt", json!({"centerDistanceMm":80})),
        ("mech_four_bar", json!({"couplerMm":10})),
        ("mech_slider_crank", json!({"rodLengthMm":20})),
        ("mech_cycloidal_cam", json!({"angleIntoRiseDeg":135})),
        ("mech_scissor_lift", json!({"linkAngleDeg":90})),
        ("mech_bearing_life", json!({"equivalentLoadN":0})),
        ("mech_bearing_life", json!({"dynamicRatingN":1e300})),
        ("mech_hertz_contact", json!({"flatPoisson":0.5})),
        ("mech_thermal_fit", json!({"maxBoreMm":19})),
        ("mech_pipe_loss", json!({"flowLPerMin":1.5})),
    ] {
        assert!(
            run(&mut Session::default(), name, example(name, patch)).is_err(),
            "{name}"
        );
    }
}
