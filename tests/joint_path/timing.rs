//! Check speed and acceleration against the emitted keys and the exported motion.
use super::*;

fn lane() -> Value {
    let mut spec = slides();
    spec["plan"]["fps"] = json!(8);
    spec["plan"]["joints"][1]["keys"] = json!([[0, 0.12]]);
    spec["timing"] = json!({"limits":{
        "feed":{"speed":1.5,"acceleration":6},
        "lift":{"speed":0.5,"acceleration":2}
    }});
    spec
}

fn near(x: f64, y: f64) {
    assert!((x - y).abs() < 1e-8, "{x} vs {y}");
}

fn rates<'a>(timing: &'a Value, name: &str) -> &'a Value {
    timing["joints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["id"] == name)
        .unwrap()
}

#[test]
fn omitting_timing_keeps_the_existing_linear_path() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut spec = lane();
    spec.as_object_mut().unwrap().remove("timing");
    write(dir, "request.json", &spec);
    let plan = solved(dir, "cell.json", "direct");
    let report = read(dir, "out/report.json");
    assert!(report.get("timing").is_none());
    assert!(report["stops"][1].get("scheduledTime").is_none());
    assert_eq!(keys(&plan, "feed"), [[0., 0.], [1., 1.]]);
    assert!((center(dir, 0.25, "Tool")[0] - 0.25).abs() < 2e-5);
}

#[test]
fn exact_limits_keep_the_deadline_and_replay_cubic_motion() {
    let tmp = fixture();
    let dir = tmp.path();
    write(dir, "request.json", &lane());
    let plan = solved(dir, "cell.json", "direct");
    let timing = &read(dir, "out/report.json")["timing"];
    assert_eq!(timing["mode"], "fixed");
    assert_eq!(timing["pass"], true);
    near(plan["duration"].as_f64().unwrap(), 1.);
    let feed = rates(timing, "feed");
    near(feed["peakSpeed"].as_f64().unwrap(), 1.5);
    near(feed["peakAcceleration"].as_f64().unwrap(), 6.);
    near(rates(timing, "lift")["peakSpeed"].as_f64().unwrap(), 0.);
    assert!((center(dir, 0.25, "Tool")[0] - 0.15625).abs() < 2e-5);
}

#[test]
fn fixed_deadline_identifies_the_limiting_rate_and_withholds_motion() {
    for (rate, cap) in [("speed", 0.75), ("acceleration", 1.5)] {
        let tmp = fixture();
        let dir = tmp.path();
        let mut spec = lane();
        spec["timing"]["limits"]["feed"][rate] = json!(cap);
        write(dir, "request.json", &spec);
        failures::rejected(dir, "timing_failed");
        let timing = &read(dir, "out/report.json")["timing"];
        assert_eq!(timing["pass"], false);
        let leg = &timing["legs"][0];
        assert_eq!(leg["limiter"], "feed");
        assert_eq!(leg["constraint"], rate);
        near(leg["required"].as_f64().unwrap(), 2.);
    }
}

fn check_peaks(plan: &Value, timing: &Value) {
    let times: Vec<f64> = serde_json::from_value(timing["times"].clone()).unwrap();
    for joint in plan["joints"].as_array().unwrap() {
        assert_eq!(joint["ease"], "smooth");
        let rate = rates(timing, joint["id"].as_str().unwrap());
        let keys: Vec<[f64; 2]> = serde_json::from_value(joint["keys"].clone()).unwrap();
        assert_eq!(keys.len(), times.len());
        let (mut v, mut a) = (0f64, 0f64);
        for (i, &[t, x]) in keys.iter().enumerate() {
            near(times[i], t);
            near(rate["values"][i].as_f64().unwrap(), x);
            if i > 0 {
                let dt = t - times[i - 1];
                let dx = (x - keys[i - 1][1]).abs();
                v = v.max(1.5 * dx / dt);
                a = a.max(6. * dx / (dt * dt));
            }
        }
        assert!(v <= rate["speed"].as_f64().unwrap() + 1e-8);
        assert!(a <= rate["acceleration"].as_f64().unwrap() + 1e-8);
        near(rate["peakSpeed"].as_f64().unwrap(), v);
        near(rate["peakAcceleration"].as_f64().unwrap(), a);
    }
}

#[test]
fn stretch_delays_the_goal_by_whole_frames_and_preserves_the_hold() {
    let tmp = fixture();
    let dir = tmp.path();
    run(dir, "build cell.json -o cell.glb", true);
    let mut spec = lane();
    spec["timing"]["mode"] = json!("stretch");
    spec["goals"] = json!({"part":"Tool","point":[0,0,0],"tolerance":1e-6,
        "targets":[[0,0,0,0],[0.6875,0.75,0,0],[1,0.75,0,0]]});
    write(dir, "request.json", &spec);
    let plan = solved(dir, "cell.glb", "routed");
    let r = read(dir, "out/report.json");
    let timing = &r["timing"];
    check_peaks(&plan, timing);
    let leg = &timing["legs"][0];
    let arrival = leg["end"].as_f64().unwrap();
    let required = leg["required"].as_f64().unwrap();
    assert!(arrival > 0.6875 && arrival >= required - 1e-8 && arrival < required + 0.125);
    let delay = arrival - 0.6875;
    near(delay * 8., (delay * 8.).round());
    near(plan["duration"].as_f64().unwrap(), 1. + delay);
    near(read(dir, "out/seed.json")["duration"].as_f64().unwrap(), 1.);
    for stop in [&r["stops"][1], &r["goals"]["samples"][1]] {
        near(stop["time"].as_f64().unwrap(), 0.6875);
        near(stop["scheduledTime"].as_f64().unwrap(), arrival);
    }
    for time in [arrival, arrival + 0.15, 1. + delay] {
        let [x, y, _] = center(dir, time, "Tool");
        assert!((x - 0.75).abs() < 2e-5 && y.abs() < 2e-5);
    }
}

#[test]
fn reversed_wrist_acceleration_governs_both_halves_of_a_split_turn() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut scene = read(dir, "cell.json");
    scene["parts"][0]["shape"]["center"] = json!([80, 0, 0]);
    write(dir, "cell.json", &scene);
    let mut spec = lane();
    spec["controls"] = json!(["motor"]);
    spec["plan"]["joints"] = json!([
        {"id":"motor","kind":"hinge","pivot":[0.375,0,0],"axis":[0,0,1],
         "parts":["Post"],"limits":[0,90],"keys":[[0,0],[1,90]]},
        {"id":"wrist","kind":"hinge","pivot":[0,0,0],"axis":[0,0,1],
         "drive":{"joint":"motor","ratio":-2},"parts":["Tool"],"limits":[-180,0]}
    ]);
    spec["timing"] = json!({"mode":"stretch","limits":{
        "motor":{"speed":360,"acceleration":720},
        "wrist":{"speed":180,"acceleration":240}
    }});
    write(dir, "request.json", &spec);
    let plan = solved(dir, "cell.json", "direct");
    let t = &read(dir, "out/report.json")["timing"];
    // A 90-degree segment takes sqrt(6 * 90 / 240) seconds at the wrist.
    near(t["legs"][0]["required"].as_f64().unwrap(), 3.);
    let segments = t["legs"][0]["segments"].as_array().unwrap();
    assert_eq!(segments.len(), 2);
    for segment in segments {
        assert_eq!(segment["limiter"], "wrist");
        assert_eq!(segment["constraint"], "acceleration");
        near(segment["required"].as_f64().unwrap(), 1.5);
    }
    near(plan["duration"].as_f64().unwrap(), 3.);
    let wrist = rates(t, "wrist");
    near(wrist["peakSpeed"].as_f64().unwrap(), 90.);
    near(wrist["peakAcceleration"].as_f64().unwrap(), 240.);
    near(wrist["values"][1].as_f64().unwrap(), -90.);
    assert!((center(dir, 1.5, "Tool")[1] + 0.08).abs() < 2e-5);
}

#[test]
fn invalid_timing_cannot_silently_export_an_unlimited_clip() {
    for (field, value) in [
        ("/timing", Value::Null),
        ("/controls", json!(["feed"])), // The fixed lift is not an actuator.
        ("/timing/mode", json!("other")),
        (
            "/timing/limits",
            json!({"feed":{"speed":2,"acceleration":6}}),
        ),
        ("/timing/limits/wrong", json!({"speed":2,"acceleration":6})),
        ("/timing/limits/feed/speed", json!(0)),
        ("/timing/limits/lift/acceleration", json!(-1)),
        ("/timing/limits/lift/extra", json!(1)),
        ("/ease", json!("linear")),
    ] {
        let tmp = fixture();
        let dir = tmp.path();
        let mut spec = lane();
        let (key, name) = field.rsplit_once('/').unwrap();
        spec.pointer_mut(key).unwrap()[name] = value;
        write(dir, "request.json", &spec);
        run(dir, "route-joints cell.json request.json -o out", false);
        assert!(!dir.join("out").exists(), "{field}");
    }
}
