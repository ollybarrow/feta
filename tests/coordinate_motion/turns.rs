use super::*;

const COMMAND: &str = "coordinate-motion scene.json go.json -o out";

fn scene(dir: &Path, parts: &[Value], plan: &Value) {
    let model = json!({"version":1,"name":"Rotors","parts":parts});
    write(dir, "scene.json", &model);
    write(dir, "go.json", plan);
}

fn centre(dir: &Path, clip: &[u8], time: f64, name: &str) -> [f64; 3] {
    let path = dir.join("frame.glb");
    fs::write(&path, pose(clip, time).unwrap()).unwrap();
    let bounds = part_bounds(&path).unwrap();
    let part = bounds.iter().find(|p| p.name == name).unwrap();
    std::array::from_fn(|i| f64::from(part.min[i] + part.max[i]) / 2.)
}

#[test]
fn tangent_arcs_collide_between_frames_even_though_their_chords_are_separate() {
    // Two unit circles touch at (1/√2, 0, 1/√2), reached at 45 degrees.
    // The straight chords lie on parallel lines more than 0.5 m apart.
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let d = std::f64::consts::SQRT_2;
    let parts = [block("A", [0., 0., 1.]), block("B", [d, 0., d - 1.])];
    let rotor = |id: &str, pivot: [f64; 3]| {
        json!({
            "id":id,"parts":[id],"turn":{"axis":[0,1,0],"pivot":pivot},
            "waypoints":[{"offset":[0,0,0],"angle":90,"frames":1}]
        })
    };
    let plan = json!({"fps":1,"clearance":0.01,
        "payloads":[rotor("A",[0.;3]),rotor("B",[d,0.,d])]});
    scene(dir, &parts, &plan);
    let result = run(dir, COMMAND, true);
    assert_eq!(result["frames"], 2);
    let hit = result["baselineConflicts"][0]["frame"].as_f64().unwrap();
    assert!(hit > 0. && hit <= 0.5);
    let schedule = read(dir, "out/schedule.json");
    let waiting = schedule["payloads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["waitFrames"] == 1)
        .unwrap();
    assert_eq!(waiting["waits"][0]["angle"].as_f64(), Some(0.));
    let clip = fs::read(dir.join("out/model.glb")).unwrap();
    for t in [0.5, 1.5] {
        let a = centre(dir, &clip, t, "A");
        let b = centre(dir, &clip, t, "B");
        assert!((a[0] - b[0]).hypot(a[2] - b[2]) > 0.7);
    }
}

#[test]
fn stationary_pin_blocks_an_arc_past_the_half_turn() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let mut plan = request();
    let red = &mut plan["payloads"][0];
    red["turn"] = json!({"axis":[0,1,0],"pivot":[0,0,0]});
    red["waypoints"] = json!([
        {"offset":[0,0,0],"angle":135,"frames":2},
        {"offset":[0,0,0],"angle":225,"frames":1}
    ]);
    let mut parts = vec![block("Red tip", [0., 0., 1.]), block("Blue", [3., 0., 0.])];
    scene(dir, &parts, &plan);
    run(dir, "coordinate-motion scene.json go.json -o clear", true);
    // This pin misses all sampled poses and the chord of the last move.
    let (x, z) = 200.37_f64.to_radians().sin_cos();
    parts.push(block("Pin", [x, 0., z]));
    scene(dir, &parts, &plan);
    let error = run(dir, COMMAND, false);
    assert!(error.to_string().contains("Pin"), "{error}");
    assert!(!dir.join("out").exists());
}

#[test]
fn signed_full_turns_follow_a_translating_pivot_in_the_baked_clip() {
    for (source, degrees) in [("scene.json", 360_f64), ("static.glb", -360.)] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let mut plan = request();
        let red = &mut plan["payloads"][0];
        red["turn"] = json!({"axis":[0,2,0],"pivot":[0.2,-0.1,0.3]});
        red["waypoints"] = json!([{"offset":[0.4,0.8,-0.2],"angle":degrees,"frames":4}]);
        let parts = [
            block("Red tip", [0.2, -0.1, 0.8]),
            block("Blue", [3., 0., 0.]),
        ];
        scene(dir, &parts, &plan);
        if source == "static.glb" {
            run(dir, "build scene.json -o static.glb", true);
        }
        let args = format!("coordinate-motion {source} go.json -o out");
        assert_eq!(run(dir, &args, true)["delayFrames"], 0);
        let schedule = read(dir, "out/schedule.json");
        let turn = &schedule["payloads"][0]["turn"];
        assert_eq!(turn["angles"][0].as_f64(), Some(degrees));
        let clip = fs::read(dir.join("out/model.glb")).unwrap();
        for tick in 0..=8 {
            let u = f64::from(tick) / 8.;
            let (s, c) = (degrees * u).to_radians().sin_cos();
            let expected = [
                0.2 + 0.4 * u + 0.5 * s,
                -0.1 + 0.8 * u,
                0.3 - 0.2 * u + 0.5 * c,
            ];
            let actual = centre(dir, &clip, u * 2., "Red tip");
            for i in 0..3 {
                assert!(
                    (actual[i] - expected[i]).abs() < 2e-5,
                    "{degrees}° at {u}: {actual:?}"
                );
            }
        }
    }
}

#[test]
fn invalid_turns_do_not_fall_back_to_sliding() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let mut plan = request();
    let red = &mut plan["payloads"][0];
    red["turn"] = json!({"axis":[0,1,0],"pivot":[0,0,0]});
    red["waypoints"][0]["angle"] = json!(45);
    let parts = [block("Red tip", [0., 0., 1.]), block("Blue", [4., 0., 0.])];
    scene(dir, &parts, &plan);
    run(dir, "coordinate-motion scene.json go.json -o valid", true);

    for (key, value) in [
        ("turn", Value::Null),
        ("turn", json!([[0, 1, 0], [0, 0, 0]])),
        ("turn", json!({"axis":[0,0,0],"pivot":[0,0,0]})),
        ("turn", json!({"axis":[0,1,0],"pivot":[0,0,1e10]})),
        ("turn", json!({"axis":[0,1,0],"pivot":[0,0,0],"extra":true})),
        ("waypoints", json!([{"offset":[1,0,0],"frames":1}])),
        (
            "waypoints",
            json!([{"offset":[1,0,0],"frames":1,"angle":null}]),
        ),
        (
            "waypoints",
            json!([{"offset":[1,0,0],"frames":1,"angle":90.01}]),
        ),
        (
            "waypoints",
            json!([{"offset":[1,0,0],"frames":41,"angle":-3601}]),
        ),
        (
            "waypoints",
            json!([{"offset":[0,0,0],"frames":1,"angle":0}]),
        ),
    ] {
        let mut bad = plan.clone();
        bad["payloads"][0][key] = value;
        write(dir, "go.json", &bad);
        run(dir, COMMAND, false);
        assert!(!dir.join("out").exists());
    }
    plan["payloads"][0].as_object_mut().unwrap().remove("turn");
    write(dir, "go.json", &plan);
    run(dir, COMMAND, false);
    assert!(!dir.join("out").exists());
}

#[test]
fn overlapping_arcs_clear_when_carriers_reach_the_same_space_at_different_times() {
    // The swept volumes share 45 degrees of the track, but the separation
    // stays constant. Testing the entire tick as one box would force a wait.
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let parts = [block("A", [0., 0., 1.]), block("B", [q, 0., q])];
    let mut plan = request();
    for (i, name) in ["A", "B"].iter().enumerate() {
        plan["payloads"][i] = json!({
            "id":name,"parts":[name],"turn":{"axis":[0,1,0],"pivot":[0,0,0]},
            "waypoints":[{"offset":[0,0,0],"angle":90,"frames":1}]
        });
    }
    scene(dir, &parts, &plan);
    let result = run(dir, COMMAND, true);
    assert_eq!(result["frames"], 1);
    assert_eq!(result["baselineConflicts"], json!([]));
}
