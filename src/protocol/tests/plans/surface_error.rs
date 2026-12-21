use super::*;

const TOOL: &str = "measure_surface_error";

#[test]
fn discover_and_run_the_example_on_both_transports() {
    let mut s = Session::default();
    for query in [
        "point cloud deviation",
        "modeling accuracy",
        "check the exported surface",
        "measure GLB accuracy",
    ] {
        let hit = operations::run(
            &mut s,
            "discover_tools",
            json!({"query":query,"limit":1,"details":true}),
        )
        .unwrap();
        assert_eq!(hit["ranked"][0], TOOL, "{query}");
        assert_eq!(hit["groups"]["delivery"][0]["readOnly"], true);
    }
    let schema = &descriptor(TOOL).unwrap()["inputSchema"];
    assert_eq!(schema["required"], json!(["name", "points", "tolerance"]));
    assert_eq!(schema["properties"]["points"]["maxItems"], 16_384);
    let mut req = schema["examples"][0].clone();
    req["ifRevision"] = json!(1);
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "put", put()),
            call(2, TOOL, req.clone()),
        ],
    );
    let nd = exchange(
        false,
        &[
            json!({"op":"put","args":put()}),
            json!({"op":TOOL,"args":req}),
            json!({"op":"inspect","args":{"name":"bar"}}),
        ],
    );
    let report = &nd[1]["result"];
    assert_eq!(&rpc[2]["result"]["structuredContent"], report);
    assert_eq!(report["pass"], true, "{nd:?}");
    assert_eq!(report["revision"], 1);
    assert_eq!(report["pointCount"], 3);
    assert_eq!(nd[2]["result"]["revision"], 1);
}

#[test]
fn packed_quantization_can_fail_a_native_pass_and_the_export_replays_it() {
    let mut s = Session::default();
    let mut bar = put();
    bar["part"]["shape"]["size"] = json!([1, 0.123446, 0.2]);
    operations::run(&mut s, "put", bar).unwrap();
    let mut req = json!({"name":"bar","points":[[0,61.723,0]],"unit":"mm","tolerance":0.001});
    let live = operations::run(&mut s, TOOL, req.clone()).unwrap();
    assert_eq!(live["native"]["pass"], true, "{live}");
    assert_eq!(live["packed"]["pass"], false, "{live}");
    assert_eq!(live["pass"], false);
    assert!(live.get("delivered").is_none());

    for standard in [false, true] {
        let file = operations::run(
            &mut s,
            "export",
            json!({"format":"glb","standard":standard}),
        )
        .unwrap();
        req["glbBase64"] = file["dataBase64"].clone();
        let delivered = operations::run(&mut Session::default(), TOOL, req.clone()).unwrap();
        let expected = if standard { "native" } else { "packed" };
        assert_eq!(delivered["delivered"], live[expected]);
        assert_eq!(delivered["pass"], standard);
        assert!(delivered.get("native").is_none() && delivered.get("packed").is_none());
    }
}

fn near(actual: &Value, expected: f64) {
    assert!(
        (actual.as_f64().unwrap() - expected).abs() < 1e-8,
        "{actual} vs {expected}"
    );
}

#[test]
fn report_uses_triangle_interiors_and_edge_witnesses_in_world_units() {
    let mut s = Session::default();
    let mut bar = put();
    bar["part"]["shape"]["size"] = json!([0.5, 0.5, 0.5]);
    operations::run(&mut s, "put", bar).unwrap();
    let req = json!({
        "name":"bar","points":[[0,0,0],[25,6,6],[37.5,10,10],[50,50,1]],
        "unit":"cm","tolerance":12.5,"includeSamples":true
    });
    let out = operations::run(&mut s, TOOL, req).unwrap();
    let native = &out["native"];
    assert_eq!(native["outsideTolerance"], 2);
    near(&native["maxErrorMm"], 250. * 2f64.sqrt());
    near(
        &native["rmsErrorMm"],
        ((3. * 250f64.powi(2) + 125f64.powi(2)) / 4.).sqrt(),
    );
    let worst = &native["worst"];
    assert_eq!(worst["index"], 3);
    let samples = native["samples"].as_array().unwrap();
    assert_eq!(samples.len(), 4);
    near(&samples[0]["errorMm"], 250.);
    near(&samples[1]["errorMm"], 0.);
    near(&samples[2]["deltaMm"][0], 125.);
    assert_eq!(samples[3]["deltaMm"], worst["deltaMm"]);
    assert_eq!(out["packed"]["samples"].as_array().unwrap().len(), 4);
    assert_eq!(worst["referenceMm"], json!([500., 500., 10.]));
    for (axis, target) in [250., 250., 10.].into_iter().enumerate() {
        near(&worst["closestMm"][axis], target);
        near(&worst["deltaMm"][axis], if axis == 2 { 0. } else { 250. });
    }

    let mut points = vec![[0.25, 0., 0.]; 19];
    points.push([0.5; 3]);
    let req = json!({"name":"bar","points":points,"tolerance":0});
    let out = operations::run(&mut s, TOOL, req).unwrap();
    assert!(out["native"].get("samples").is_none());
    near(&out["native"]["p95ErrorMm"], 0.);
    near(&out["native"]["maxErrorMm"], 250. * 3f64.sqrt());
    assert_eq!(out["native"]["outsideTolerance"], 1);
}

#[test]
fn invalid_samples_or_sources_cannot_be_silently_ignored() {
    let mut s = Session::default();
    operations::run(&mut s, "put", put()).unwrap();
    for (key, value) in [
        ("name", json!("other")),
        ("points", json!([])),
        ("points", json!(vec![[0.; 3]; 16_385])),
        ("points", json!([[0, 0]])),
        ("points", json!([[0, 0, 0, 0]])),
        ("points", json!([[0, 0, 1e100]])),
        ("unit", json!("yard")),
        ("includeSamples", json!(1)),
        ("tolerance", json!(-1)),
        ("glbBase64", json!("broken")),
        ("glbBase64", json!("ZmV0YQ==")),
    ] {
        let mut req = json!({"name":"bar","points":[[0,0,0]],"tolerance":1});
        req[key] = value;
        assert!(operations::run(&mut s, TOOL, req).is_err(), "{key}");
    }
    assert_eq!(s.revision, 1);
}

#[test]
fn inclusive_mm_boundary_survives_metre_subtraction_without_hiding_errors() {
    let mut s = Session::default();
    let mut bar = put();
    bar["part"]["shape"]["size"] = json!([1, 1, 1]);
    operations::run(&mut s, "put", bar).unwrap();
    for (x, expected) in [(501., true), (501.0001, false)] {
        let out = operations::run(
            &mut s,
            TOOL,
            json!({
                "name":"bar","unit":"mm","points":[[x,0,0]],"tolerance":1
            }),
        )
        .unwrap();
        assert_eq!(out["native"]["pass"], expected, "{out}");
    }
}
