use super::*;

fn slide() -> Value {
    json!({
        "part":"Tool tip","point":[0.5,0.1,0],"ease":"smooth","controls":["feed"],
        "targets":[[0,0.5,0.1,0],[1,0.9,0.1,0]], "refine":true,
        "plan":{"name":"Eased feed","duration":1,"fps":1,"joints":[
            {"id":"feed","kind":"slider","axis":[1,0,0],"parts":["Tool tip"],
             "keys":[[0,0]],"limits":[0,0.5]}
        ]}
    })
}

#[test]
fn refinement_finds_an_error_that_endpoints_and_midpoint_miss() {
    let tmp = fixture();
    let dir = tmp.path();
    write(dir, "request.json", &slide());
    run(dir, "solve-motion arm.json request.json -o out", true);
    let report = read(dir, "out/report.json");
    let passes = report["playback"].as_array().unwrap();
    assert_eq!(passes[0]["keys"], 2);
    assert!((passes[0]["maxError"].as_f64().unwrap() - 0.0375).abs() < 1e-7);
    let last = passes.last().unwrap();
    assert_eq!(last["intervalsOverTolerance"], 0);
    assert!(last["maxError"].as_f64().unwrap() <= 0.001);
    let plan = read(dir, "out/motion.json");
    let keys = plan["joints"][0]["keys"].as_array().unwrap();
    assert!(keys.len() > 2);
    assert_eq!(last["keys"], keys.len());
    for pair in keys.windows(2) {
        let [t, a] = serde_json::from_value::<[f64; 2]>(pair[0].clone()).unwrap();
        let [end, b] = serde_json::from_value::<[f64; 2]>(pair[1].clone()).unwrap();
        for f in [0.25, 0.5, 0.75] {
            let u = t + (end - t) * f;
            let expected = 0.4 * u * u * (3. - 2. * u);
            assert!((a + (b - a) * f - expected).abs() < 0.001);
        }
    }
}

#[test]
fn exhausted_refinement_does_not_publish_undersampled_animation() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut request = slide();
    request["tolerance"] = json!(1e-7);
    write(dir, "request.json", &request);
    run(dir, "solve-motion arm.json request.json -o out", false);
    let report = read(dir, "out/report.json");
    assert_eq!(report["pass"], false);
    assert_eq!(report["playback"].as_array().unwrap().len(), 7);
    assert!(!dir.join("out/model.glb").exists());
}

#[test]
fn a_straight_arm_can_fold_to_reach_a_target_along_its_axis() {
    let tmp = fixture();
    let dir = tmp.path();
    let request = json!({
        "part":"Tool tip","point":[0.5,0.1,0],"controls":["base","elbow"],
        "targets":[[0,0.5,0.1,0],[1,0.3,0.1,0]],
        "plan":{"name":"Fold","duration":1,"fps":8,"joints":[
            {"id":"base","kind":"hinge","axis":[0,0,1],"pivot":[0,0.1,0],
                "limits":[-80,0],"keys":[[0,0]]},
            {"id":"elbow","kind":"hinge","axis":[0,0,1],"pivot":[0.25,0.1,0],
                "limits":[0,150],"parent":"base","parts":["Tool tip"],"keys":[[0,0]]}
        ]}
    });
    write(dir, "request.json", &request);
    run(dir, "solve-motion arm.json request.json -o out", true);
    let report = read(dir, "out/report.json");
    let end = &report["samples"][8]["values"];
    let angle = 0.6_f64.acos().to_degrees();
    assert!((end["base"].as_f64().unwrap() + angle).abs() < 0.001);
    assert!((end["elbow"].as_f64().unwrap() - 2. * angle).abs() < 0.001);
}
