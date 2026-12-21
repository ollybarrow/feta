use super::*;

// Forward kinematics for the example in millimetres, without Feta's transforms.
// Apply the innermost roll first, then tilt, pan and the three stage translations.
fn lens_position(joints: &Value) -> [f64; 3] {
    let value = |name: &str| joints[name].as_f64().unwrap();
    let angle = |name: &str| value(name).to_radians().sin_cos();
    let (s, c) = angle("Roll");
    let (x, y) = (7. * c + 5.5 * s, 7. * s - 5.5 * c);
    let (s, c) = angle("Tilt");
    let (y, z) = (y * c - 47. * s, y * s + 47. * c);
    let (s, c) = angle("Pan");
    [
        c * x + s * z + 1000. * value("Truck"),
        y + 1000. * value("Lift"),
        c * z - s * x + 1000. * value("Dolly"),
    ]
}

#[test]
fn ember_six_axis_rig_turns_to_portrait_about_the_front_of_the_lens() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::copy("examples/video/camera.json", dir.join("camera.json")).unwrap();
    fs::copy("examples/motion/ember-pose.json", dir.join("request.json")).unwrap();
    run(dir, "solve-motion camera.json request.json -o out", true);
    let report = read(dir, "out/report.json");
    let passes = report["playback"].as_array().unwrap();
    let last = passes.last().unwrap();
    assert!(passes[0]["maxError"].as_f64().unwrap() <= 0.00005);
    assert!(passes[0]["maxAngleError"].as_f64().unwrap() > 0.05);
    assert!(last["maxError"].as_f64().unwrap() <= 0.00005);
    assert!(last["maxAngleError"].as_f64().unwrap() <= 0.05);

    let samples = report["samples"].as_array().unwrap();
    for sample in samples {
        let lens = lens_position(&sample["values"]);
        assert!(distance(lens, [7., -5.5, 47.]) <= 0.05, "{sample}");
    }
    let portrait = samples.iter().find(|s| s["time"] == 4.25).unwrap();
    for (name, expected) in [("Pan", 5.), ("Tilt", -6.), ("Roll", 90.)] {
        let value = portrait["values"][name].as_f64().unwrap();
        assert!((value - expected).abs() < 0.05, "{name} was {value}");
    }
}
