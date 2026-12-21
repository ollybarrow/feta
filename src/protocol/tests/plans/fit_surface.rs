use super::*;

const TOOL: &str = "fit_surface";

// Both directions curve. Neither pair of opposing edges alone can fit the panel.
fn panel() -> Value {
    json!({
        "name":"panel","unit":"mm","tolerance":0.2,"ifRevision":1,
        "u":[0,0.25,0.75,1],"v":[0,0.25,1],"flip":true,
        "grid":[
            [[0,0,0],[25,6,0],[75,6,0],[100,0,0]],
            [[0,3,20],[25,9,20],[75,9,20],[100,3,20]],
            [[0,0,80],[25,6,80],[75,6,80],[100,0,80]]
        ]
    })
}

#[test]
fn discover_a_read_only_grid_fit_with_a_revision_guard() {
    let hits = exchange(
        false,
        &[json!({"op":"discover_tools","args":{"query":"fit surface","limit":1}})],
    );
    assert_eq!(hits[0]["result"]["ranked"][0], TOOL);
    let tools = tools::descriptors(Mode::Full, true);
    let fit = tools.iter().find(|t| t["name"] == TOOL).unwrap();
    assert_eq!(
        fit["annotations"],
        json!({"readOnlyHint":true,"openWorldHint":false})
    );
    let fields = &fit["inputSchema"]["properties"];
    assert_eq!(fields["grid"]["type"], "array");
    assert_eq!(fields["checkpoints"]["type"], "array");
    assert_eq!(fields["ifRevision"]["type"], "integer");
}

#[test]
fn both_transports_fit_the_same_editable_panel_and_only_put_changes_the_scene() {
    let nd = exchange(
        false,
        &[
            json!({"op":"put","args":put()}),
            json!({"op":TOOL,"args":panel()}),
            json!({"op":"inspect"}),
        ],
    );
    assert_eq!(nd[1]["ok"], true, "{}", nd[1]);
    let fit = &nd[1]["result"];
    assert_eq!(fit["pass"], true, "{fit}");
    assert_eq!(fit["revision"], 1);
    assert_eq!(nd[2]["result"]["revision"], 1);
    assert_eq!(nd[2]["result"]["parts"], 1);
    let report = &fit["report"];
    assert!(report["initialErrorMm"].as_f64().unwrap() > 0.2);
    assert!(report["fitErrorMm"].as_f64().unwrap() <= 0.1);
    assert!(report["boundMm"].as_f64().unwrap() <= 0.1);
    assert_eq!(report["columns"], 3);
    assert_eq!(fit["part"]["shape"]["v"], json!([0., 0.25, 1.]));
    assert!(report["packed"]["maxErrorMm"].as_f64().unwrap() <= 0.2);
    assert_eq!(report["packed"]["pass"], true);
    let shape = &fit["part"]["shape"];
    assert_eq!(shape["type"], "spline_surface");
    assert_eq!(shape["flip"], true);
    let tolerance = shape["tolerance"].as_f64().unwrap();
    assert!(tolerance > 0. && tolerance <= 0.0002);
    let rows = shape["grid"].as_array().unwrap();
    let last = rows.last().unwrap().as_array().unwrap();
    assert_eq!(report["rows"], rows.len());
    assert_eq!(report["columns"], last.len());
    assert_eq!(last.last().unwrap(), &json!([0.1, 0., 0.08]));

    let apply = json!({"part":fit["part"],"ifRevision":fit["revision"]});
    let verify = json!({
        "name":"panel","ifRevision":2,"unit":"mm","tolerance":0.2,
        "points":[[25,9,20],[75,6,80],[100,3,20]]
    });
    let rpc = exchange(
        true,
        &[
            hello(),
            ready(),
            call(1, "put", put()),
            call(2, TOOL, panel()),
            call(3, "put", apply.clone()),
            call(4, "inspect", json!({"name":"panel"})),
            call(5, "measure_surface_error", verify),
            call(6, TOOL, panel()),
            call(7, "put", apply),
            call(8, "undo", json!({"ifRevision":2})),
            call(9, "inspect", json!({"name":"bar"})),
        ],
    );
    let result = |i: usize| &rpc[i]["result"]["structuredContent"];
    assert_eq!(result(2), fit);
    assert_eq!(result(3)["revision"], 2);
    assert_eq!(result(4)["source"], fit["part"]);
    assert_eq!(result(5)["pass"], true, "{}", result(5));
    for i in [6, 7] {
        assert_eq!(result(i)["error"]["code"], "revision_conflict");
    }
    assert_eq!(result(8)["revision"], 3);
    assert_eq!(result(8)["parts"], 1);
    assert_eq!(result(9)["source"]["name"], "bar");
}

#[test]
fn insufficient_controls_and_bad_checkpoints_return_evidence_without_a_part() {
    let mut limited = panel();
    limited["maxRows"] = json!(2);
    limited["maxColumns"] = json!(2);
    let mut missed = panel();
    missed["checkpoints"] = json!([[50, 100, 40]]);
    let nd = exchange(
        false,
        &[
            json!({"op":"put","args":put()}),
            json!({"op":TOOL,"args":limited}),
            json!({"op":TOOL,"args":missed}),
            json!({"op":"inspect"}),
        ],
    );
    for reply in &nd[1..3] {
        assert_eq!(reply["ok"], true, "{reply}");
        let fit = &reply["result"];
        assert_eq!(fit["pass"], false);
        assert_eq!(fit.get("part"), Some(&Value::Null));
        assert_eq!(fit["revision"], 1);
    }
    let report = &nd[1]["result"]["report"];
    assert_eq!(report["rows"], 2);
    assert_eq!(report["columns"], 2);
    assert!(report["fitErrorMm"].as_f64().unwrap() > 0.2);
    let checked = &nd[2]["result"]["report"];
    assert_eq!(checked["packed"]["pass"], false);
    assert!(checked["packed"]["maxErrorMm"].as_f64().unwrap() > 80.);
    assert_eq!(nd[3]["result"]["revision"], 1);
    assert_eq!(nd[3]["result"]["parts"], 1);
}

#[test]
fn reject_bad_knots_grids_and_tolerances_before_fitting() {
    let mut session = Session::default();
    operations::run(&mut session, "put", put()).unwrap();
    let before = session.scene();
    let mut ragged = panel()["grid"].take();
    ragged[1].as_array_mut().unwrap().pop();
    for (field, value) in [
        ("u", json!([0, 0.5, 0.5, 1])),
        ("v", json!([0, 1])),
        ("grid", ragged),
        ("tolerance", json!(0)),
        ("maxRows", json!(65)),
        ("maxColumns", json!(1)),
    ] {
        let mut args = panel();
        args[field] = value;
        let fault = operations::run(&mut session, TOOL, args).unwrap_err();
        assert_eq!(fault.code, "invalid_request", "{field}");
    }
    assert_eq!(session.revision, 1);
    assert_eq!(session.scene(), before);
}

#[test]
fn exactly_half_the_deviation_budget_is_available_for_fitting() {
    let mut s = Session::default();
    for (y, pass) in [(20.1, true), (20.10001, false)] {
        let out = operations::run(
            &mut s,
            TOOL,
            json!({
                "name":"panel","unit":"mm","tolerance":0.2,"maxColumns":2,
                "grid":[[[0,20,0],[50,y,0],[100,20,0]],[[0,20,50],[50,y,50],[100,20,50]]]
            }),
        )
        .unwrap();
        assert_eq!(out["pass"], pass, "{out}");
    }
}
