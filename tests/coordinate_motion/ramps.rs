use super::*;

const COMMAND: &str = "coordinate-motion scene.json go.json -o out";

fn swing(dir: &Path) -> Value {
    let parts = [
        block("Red tip", [0., 0., 0.25]),
        block("Blue", [3., 0., 0.]),
    ];
    let model = json!({"version":1,"name":"Lift","parts":parts});
    write(dir, "scene.json", &model);
    let mut plan = request();
    plan["fps"] = json!(8);
    let red = &mut plan["payloads"][0];
    red["turn"] = json!({"axis":[0,2,0],"pivot":[0,0,0]});
    red["limits"] = json!({"speed":0.95,"acceleration":3,
        "angularSpeed":340,"angularAcceleration":1050});
    red["waypoints"] = json!([{"offset":[0.3,0.4,0],"angle":-180}]);
    plan
}

#[test]
fn translation_and_rotation_share_a_quintic_clock_in_the_baked_glb() {
    for source in ["scene.json", "static.glb"] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        write(dir, "go.json", &swing(dir));
        if source == "static.glb" {
            run(dir, "build scene.json -o static.glb", true);
        }
        let args = format!("coordinate-motion {source} go.json -o out");
        assert_eq!(run(dir, &args, true)["frames"], 8);
        let schedule = read(dir, "out/schedule.json");
        assert!(schedule["payloads"][1].get("profile").is_none());
        let profile = &schedule["payloads"][0]["profile"];
        assert_eq!(profile["kind"], "quintic");
        let leg = &profile["legs"][0];
        assert_eq!(leg["frames"], 8);
        for (key, expected) in [
            ("distance", 0.5),
            ("degrees", -180.),
            ("peakSpeed", 0.9375),
            ("peakAcceleration", 5. / 3f64.sqrt()),
            ("peakAngularSpeed", 337.5),
            ("peakAngularAcceleration", 1800. / 3f64.sqrt()),
        ] {
            assert!(
                (leg[key].as_f64().unwrap() - expected).abs() < 1e-9,
                "{key}"
            );
        }
        let clip = fs::read(dir.join("out/model.glb")).unwrap();
        let frame = dir.join("frame.glb");
        let progress = |tick| {
            let u = f64::from(tick) / 8.;
            u.powi(3) * (10. - 15. * u + 6. * u * u)
        };
        // GLB interpolates the translation and signed arc between baked samples.
        for i in 0_u32..=16 {
            let f = (progress(i / 2) + progress(i.div_ceil(2))) / 2.;
            let (s, c) = (-180. * f).to_radians().sin_cos();
            let target = [0.3 * f + 0.25 * s, 0.4 * f, 0.25 * c];
            fs::write(&frame, pose(&clip, f64::from(i) / 16.).unwrap()).unwrap();
            let parts = part_bounds(&frame).unwrap();
            let tip = parts.iter().find(|p| p.name == "Red tip").unwrap();
            for (j, value) in target.into_iter().enumerate() {
                let actual = f64::from(tip.min[j] + tip.max[j]) / 2.;
                assert!((actual - value).abs() < 2e-5, "sample {i} axis {j}");
            }
        }
    }
}

#[test]
fn each_limit_can_extend_the_minimum_duration() {
    for (field, limit, minimum, frames) in [
        ("speed", 0.74, 1, 11),
        ("acceleration", 2., 1, 10),
        ("angularSpeed", 200., 1, 14),
        ("angularAcceleration", 768., 1, 10),
        ("angularAcceleration", 768., 13, 13),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let mut plan = swing(dir);
        let red = &mut plan["payloads"][0];
        red["limits"][field] = json!(limit);
        red["waypoints"][0]["frames"] = json!(minimum);
        write(dir, "go.json", &plan);
        assert_eq!(run(dir, COMMAND, true)["frames"], frames, "{field}");
    }
}

#[test]
fn a_midway_stop_must_be_a_waypoint_to_allow_braking() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut plan = request();
    // Blue visits Red's start at tick 4 and its goal at tick 10. Red must
    // leave early, then stop between those positions to let Blue through.
    plan["payloads"][1]["waypoints"] = json!([
        {"offset":[-0.5,0,0.5],"frames":4},
        {"offset":[0,0,1],"frames":3},
        {"offset":[0.5,0,0.5],"frames":3},
        {"offset":[0.5,0,0],"frames":3}
    ]);
    plan["payloads"][0]["limits"] = json!({"speed":3,"acceleration":5});
    plan["payloads"][0]["waypoints"][0]["frames"] = json!(8);
    write(dir, "go.json", &plan);
    run(dir, COMMAND, false);
    assert!(!dir.join("out").exists());
    plan["payloads"][0]["waypoints"] = json!([
        {"offset":[0.5,0,0]}, {"offset":[1,0,0]}
    ]);
    write(dir, "go.json", &plan);
    run(dir, COMMAND, true);
    let schedule = read(dir, "out/schedule.json");
    let red = &schedule["payloads"][0];
    assert_eq!(red["travelFrames"], 8);
    let waits = red["waits"].as_array().unwrap();
    assert!(waits.iter().any(|w| w["offset"][0] == 0.5));
    for wait in waits {
        let start = wait["startFrame"].as_u64().unwrap() as usize;
        let stop = schedule["progress"][start][0].as_u64().unwrap();
        assert!(matches!(stop, 0 | 4));
    }
    assert_eq!(read(dir, "out/report.json")["pass"], true);
}

#[test]
fn malformed_or_unattainable_limits_do_not_publish() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let mut valid = swing(dir);
    valid["payloads"][0]["waypoints"][0]["frames"] = json!(8);
    for (field, value) in [
        ("/limits", Value::Null),
        ("/limits", json!({})),
        ("/limits", json!([1, 2, 3, 4])),
        ("/limits", json!({"speed":1,"acceleration":2})),
        (
            "/limits",
            json!({"angularSpeed":300,"angularAcceleration":900}),
        ),
        ("/limits/speed", json!(0)),
        ("/limits/acceleration", json!(-1)),
        ("/limits/angularSpeed", json!(0.01)),
        ("/limits/angularAcceleration", Value::Null),
        ("/waypoints/0/frames", Value::Null),
        ("/waypoints/0/frames", json!(0)),
    ] {
        let mut bad = valid.clone();
        *bad["payloads"][0].pointer_mut(field).unwrap() = value;
        write(dir, "go.json", &bad);
        run(dir, COMMAND, false);
        assert!(!dir.join("out").exists());
    }
}

#[test]
fn ramping_changes_which_paths_conflict() {
    // At tick two the linear move would be 0.25 m along each axis, so
    // the two 4 cm parts miss. Easing Red puts both at the origin.
    let tmp = fixture();
    let dir = tmp.path();
    let mut parts = [
        block("Red tip", [-0.103515625, 0., 0.]),
        block("Blue", [0., 0., -0.25]),
    ];
    for part in &mut parts {
        part["shape"]["size"] = json!([0.04, 0.04, 0.04]);
    }
    let model = json!({"version":1,"name":"Gates","parts":parts});
    write(dir, "scene.json", &model);
    let mut plan = request();
    for payload in plan["payloads"].as_array_mut().unwrap() {
        payload["waypoints"][0]["frames"] = json!(8);
    }
    write(dir, "go.json", &plan);
    let direct = run(dir, "coordinate-motion scene.json go.json -o direct", true);
    assert_eq!(direct["baselineConflicts"], json!([]));
    plan["payloads"][0]["limits"] = json!({"speed":1,"acceleration":1});
    write(dir, "go.json", &plan);
    let result = run(dir, COMMAND, true);
    assert_eq!(result["nominalFrames"], 8);
    assert_eq!(result["delayFrames"], 1);
    assert_eq!(result["baselineConflicts"].as_array().unwrap().len(), 1);
    run(
        dir,
        "animate scene.json out/baseline.json -o blocked",
        false,
    );
    assert_eq!(read(dir, "blocked/report.json")["pass"], false);
}
