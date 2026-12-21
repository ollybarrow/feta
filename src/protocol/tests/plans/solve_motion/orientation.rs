use super::*;

fn turning_example() -> Value {
    descriptor(TOOL).unwrap()["inputSchema"]["examples"][1].clone()
}

#[test]
fn agents_can_solve_and_replay_a_moving_quarter_turn() {
    let mut args = turning_example();
    args["ifRevision"] = json!(1);
    let nd = exchange(
        false,
        &[
            json!({"op":"put","args":carriage()}),
            json!({"op":TOOL,"args":args}),
        ],
    );
    assert_eq!(nd[1]["ok"], true, "{}", nd[1]);
    let out = &nd[1]["result"];
    let report = &out["report"];
    assert_eq!(report["pass"], true, "{report}");
    assert_eq!(report["angleTolerance"], 0.1);
    assert!(report["maxAngleError"].as_f64().unwrap() <= 0.1);
    let last = report["playback"].as_array().unwrap().last().unwrap();
    assert!(last["maxAngleError"].as_f64().unwrap() <= 0.1);

    // Translation and rotation are independent. At each key the slide travels
    // 100 mm/s and the attached wrist turns 90 degrees/s around the Z axis.
    let samples = report["samples"].as_array().unwrap();
    assert_eq!(samples.len(), 9);
    for sample in samples {
        let t = sample["time"].as_f64().unwrap();
        let feed = sample["values"]["feed"].as_f64().unwrap();
        let wrist = sample["values"]["wrist"].as_f64().unwrap();
        assert!((feed - 0.1 * t).abs() <= 0.001);
        assert!((wrist - 90. * t).abs() <= 0.1);
        assert!(sample["angleError"].as_f64().unwrap() <= 0.1);
        for field in ["targetOrientation", "actualOrientation"] {
            let [x, y, z, w]: [f64; 4] = serde_json::from_value(sample[field].clone()).unwrap();
            assert!((x * x + y * y + z * z + w * w - 1.).abs() < 1e-9);
            assert!(x.abs() < 1e-9 && y.abs() < 1e-9);
            // Rotating +X gives the signed angle regardless of quaternion sign.
            let angle = (2. * z * w).atan2(1. - 2. * z * z).to_degrees();
            assert!((angle - 90. * t).abs() <= 0.1);
        }
    }
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "put", carriage()),
            call(2, TOOL, args),
            call(
                3,
                "simulate_motion",
                json!({"plan":out["motion"],"ifRevision":1}),
            ),
        ],
    );
    assert_eq!(&rpc[2]["result"]["structuredContent"], out);
    assert_eq!(
        rpc[3]["result"]["structuredContent"]["report"]["pass"],
        true
    );
}

#[test]
fn meeting_position_alone_cannot_publish_a_turn_beyond_wrist_limits() {
    let mut args = turning_example();
    args["targets"][1][1] = json!(0);
    args["plan"]["joints"][1]["limits"] = json!([0, 5]);
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "put", carriage()),
            call(2, TOOL, args),
        ],
    );
    let miss = &rpc[2]["result"]["structuredContent"];
    assert_eq!(miss["revision"], 1);
    assert_eq!(miss.get("motion"), Some(&Value::Null));
    let report = &miss["report"];
    assert_eq!(report["pass"], false);
    assert!(report["maxError"].as_f64().unwrap() <= 0.001);
    // The very first step needs 11.25 degrees while the wrist can turn only five.
    assert_eq!(report["sampleCount"], 2);
    let required = 90. / 8.;
    assert!(report["maxAngleError"].as_f64().unwrap() >= required - 5. - 1e-6);
}

#[test]
fn orientation_arguments_are_optional_and_checked_together() {
    let schema = &descriptor(TOOL).unwrap()["inputSchema"];
    let fields = &schema["properties"];
    let rotation = &fields["orientations"]["items"];
    assert_eq!(rotation["minItems"], 4);
    assert_eq!(rotation["maxItems"], 4);
    assert_eq!(rotation["not"]["const"], json!([0, 0, 0, 0]));
    assert_eq!(fields["angleTolerance"]["default"], 0.5);
    assert_eq!(fields["angleTolerance"]["maximum"], 180);
    assert_eq!(
        schema["dependentRequired"]["angleTolerance"],
        json!(["orientations"])
    );
    let mut s = Session::default();
    operations::run(&mut s, "put", carriage()).unwrap();
    let mut lone = example();
    lone["angleTolerance"] = json!(1);
    assert!(operations::run(&mut s, TOOL, lone).is_err());
    let mut args = turning_example();
    args.as_object_mut().unwrap().remove("angleTolerance");
    let solved = operations::run(&mut s, TOOL, args.clone()).unwrap();
    assert_eq!(solved["report"]["angleTolerance"], 0.5);
    for (key, value) in [
        ("orientations", json!([[0, 0, 0, 1]])),
        ("orientations", json!([[0, 0, 0, 1], [0, 0, 0, 0]])),
        ("angleTolerance", json!(0)),
        ("angleTolerance", json!(181)),
    ] {
        let mut bad = args.clone();
        bad[key] = value;
        assert!(operations::run(&mut s, TOOL, bad).is_err(), "{key}");
    }
}
