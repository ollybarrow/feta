use super::*;

fn assert_rotation(q: &Value, expected: [f64; 4]) {
    let actual = serde_json::from_value::<[f64; 4]>(q.clone()).unwrap();
    // q and -q encode the same rotation.
    let err = |s: f64| {
        actual
            .iter()
            .zip(expected)
            .all(|(a, e)| (a - s * e).abs() < 1e-5)
    };
    assert!(err(1.) || err(-1.), "{actual:?} vs {expected:?}");
}

#[test]
fn world_orientation_under_a_rotated_parent_replays_on_native_and_glb() {
    // A fixed Z quarter-turn puts the local roll axis along world Y.
    // Three slides must keep a point 50 mm off that axis on a straight path.
    // The last quaternion is negated and both are deliberately non-unit.
    let spec = json!({
        "part":"Tool tip","point":[0.5,0.05,0],"controls":["x","y","z","roll"],
        "targets":[[0,0.45,0,0],[1,0.45,0.1,0]], "tolerance":0.00001,
        "orientations":[[0,0,1,1],[-1,-1,-1,-1]],"angleTolerance":0.001,
        "plan":{"name":"Roll and feed","duration":1,"fps":4,"joints":[
            {"id":"x","kind":"slider","axis":[1,0,0],"limits":[-0.2,0.2],"keys":[[0,0]]},
            {"id":"y","kind":"slider","axis":[0,1,0],"parent":"x",
             "limits":[-0.2,0.2],"keys":[[0,0]]},
            {"id":"z","kind":"slider","axis":[0,0,1],"parent":"y",
             "limits":[-0.2,0.2],"keys":[[0,0]]},
            {"id":"base","kind":"hinge","axis":[0,0,1],"parent":"z",
             "pivot":[0.5,0,0],"keys":[[0,90]]},
            {"id":"roll","kind":"hinge","axis":[1,0,0],"parent":"base",
             "pivot":[0.5,0,0],"limits":[-100,100],"parts":["Tool tip"],"keys":[[0,0]]}
        ]}
    });
    for source in ["arm.json", "arm.glb"] {
        let tmp = fixture();
        let dir = tmp.path();
        if source == "arm.glb" {
            run(dir, "build arm.json -o arm.glb", true);
        }
        write(dir, "request.json", &spec);
        run(
            dir,
            &format!("solve-motion {source} request.json --review -o out"),
            true,
        );
        let report = read(dir, "out/report.json");
        assert_eq!(report["pass"], true);
        assert_eq!(report["angleTolerance"], 0.001);
        assert_eq!(report["sampleCount"], 5);
        let mut peak = 0_f64;
        for (i, sample) in report["samples"].as_array().unwrap().iter().enumerate() {
            let t = i as f64 / 4.;
            let theta = (90. * t).to_radians();
            let (s, c) = (theta / 2.).sin_cos();
            let rotation = [s, s, c, c].map(|a| a * std::f64::consts::FRAC_1_SQRT_2);
            assert_rotation(&sample["targetOrientation"], rotation);
            assert_rotation(&sample["actualOrientation"], rotation);
            let error = (sample["values"]["roll"].as_f64().unwrap() - 90. * t).abs();
            assert!(error <= 0.001);
            assert!((sample["angleError"].as_f64().unwrap() - error).abs() < 1e-5);
            peak = peak.max(error);

            run(
                dir,
                &format!("pose out/model.glb --time {t} -o {i}.glb"),
                true,
            );
            let parts = part_bounds(&dir.join(format!("{i}.glb"))).unwrap();
            let tip = parts.iter().find(|p| p.name == "Tool tip").unwrap();
            let center = std::array::from_fn(|k| f64::from(tip.min[k] + tip.max[k]) * 0.5);
            // The mesh centre lies another 50 mm beyond the tracking point.
            let expected = [0.45 - 0.05 * theta.cos(), 0.1 * t, 0.05 * theta.sin()];
            assert!(
                distance(center, expected) < 3e-5,
                "{t}s: {center:?} vs {expected:?}"
            );
        }
        assert!((report["maxAngleError"].as_f64().unwrap() - peak).abs() < 1e-5);
    }
}

fn turn() -> Value {
    json!({
        "part":"Tool tip","point":[0.5,0.1,0],"controls":["turn"],
        "targets":[[0,0.5,0.1,0],[1,0.5,0.1,0]],
        "orientations":[[0,0,0,1],[0,0,1,1]],"ease":"smooth","refine":true,
        "plan":{"name":"In place","duration":1,"fps":1,"joints":[
            {"id":"turn","kind":"hinge","axis":[0,0,1],"pivot":[0.5,0.1,0],
             "parts":["Tool tip"],"limits":[0,90],"keys":[[0,0]]}
        ]}
    })
}

#[test]
fn angular_error_alone_refines_a_turn_about_a_stationary_point() {
    let tmp = fixture();
    let dir = tmp.path();
    write(dir, "request.json", &turn());
    run(dir, "solve-motion arm.json request.json -o out", true);
    let report = read(dir, "out/report.json");
    assert_eq!(report["angleTolerance"], 0.5);
    let passes = report["playback"].as_array().unwrap();
    let first = &passes[0];
    assert_eq!(first["keys"], 2);
    assert!(first["maxError"].as_f64().unwrap() < 1e-10);
    // At quarter time the linear clip turns 22.5 degrees vs 14.0625 requested.
    assert!((first["maxAngleError"].as_f64().unwrap() - 8.4375).abs() < 1e-4);
    assert_eq!(first["intervalsOverTolerance"], 1);
    let last = passes.last().unwrap();
    assert_eq!(last["intervalsOverTolerance"], 0);
    assert!(last["maxAngleError"].as_f64().unwrap() <= 0.5);
    let motion = read(dir, "out/motion.json");
    let keys = motion["joints"][0]["keys"].as_array().unwrap();
    assert!(keys.len() > 2);
    for pair in keys.windows(2) {
        let [a, start] = serde_json::from_value::<[f64; 2]>(pair[0].clone()).unwrap();
        let [b, end] = serde_json::from_value::<[f64; 2]>(pair[1].clone()).unwrap();
        for u in [0.25, 0.5, 0.75] {
            let t = a + u * (b - a);
            let goal = 90. * t * t * (3. - 2. * t);
            assert!((start + u * (end - start) - goal).abs() <= 0.5);
        }
    }
}

#[test]
fn exact_position_cannot_override_an_angle_limit_or_failed_refinement() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut spec = turn();
    spec["plan"]["joints"][0]["limits"] = json!([0, 30]);
    write(dir, "request.json", &spec);
    run(dir, "solve-motion arm.json request.json -o limited", false);
    let report = read(dir, "limited/report.json");
    assert_eq!(report["pass"], false);
    assert!(report["maxError"].as_f64().unwrap() < 1e-10);
    assert!((report["maxAngleError"].as_f64().unwrap() - 60.).abs() < 1e-5);
    assert_eq!(fs::read_dir(dir.join("limited")).unwrap().count(), 1);

    let mut spec = turn();
    spec["angleTolerance"] = json!(0.001);
    write(dir, "request.json", &spec);
    run(dir, "solve-motion arm.json request.json -o fine", false);
    let report = read(dir, "fine/report.json");
    assert_eq!(report["pass"], false);
    assert!(report["maxAngleError"].as_f64().unwrap() <= 0.001);
    let passes = report["playback"].as_array().unwrap();
    assert_eq!(passes.len(), 7);
    assert!(passes.last().unwrap()["maxAngleError"].as_f64().unwrap() > 0.001);
    assert_eq!(fs::read_dir(dir.join("fine")).unwrap().count(), 1);
}

#[test]
fn invalid_orientation_requests_cannot_silently_fall_back_to_position_only() {
    let tmp = fixture();
    let dir = tmp.path();
    for (path, value) in [
        ("/orientations", Value::Null),
        ("/orientations", json!([])),
        ("/orientations", json!([[0, 0, 0, 1]])),
        ("/orientations/1", json!([0, 0, 0, 0])),
        ("/orientations/1", json!([0, 0, 1])),
        ("/angleTolerance", Value::Null),
        ("/angleTolerance", json!(0)),
        ("/angleTolerance", json!(180.01)),
    ] {
        let mut spec = turn();
        spec["angleTolerance"] = json!(0.1);
        *spec.pointer_mut(path).unwrap() = value;
        write(dir, "request.json", &spec);
        run(dir, "solve-motion arm.json request.json -o bad", false);
        assert!(!dir.join("bad").exists(), "{spec}");
    }
    let mut spec = request();
    spec["angleTolerance"] = json!(1);
    write(dir, "request.json", &spec);
    run(dir, "solve-motion arm.json request.json -o bad", false);
    assert!(!dir.join("bad").exists());
}
