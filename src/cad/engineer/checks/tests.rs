use super::*;

fn check(metric: &str) -> Value {
    json!({"label": metric, "part":"panel", "metric": metric, "min":1})
}

fn parse(raw: Value) -> Result<Vec<Check>, String> {
    let checks: Vec<Check> = serde_json::from_value(raw).map_err(|e| e.to_string())?;
    validate(&checks)?;
    Ok(checks)
}

#[test]
fn selected_body_metrics_and_mass_conversion() {
    let mut mass = check("mass_g");
    mass["density_g_cm3"] = json!(2.7);
    let goals = parse(json!([
        check("span_x_mm"),
        check("span_y_mm"),
        check("span_z_mm"),
        check("volume_mm3"),
        check("area_mm2"),
        check("solids"),
        mass
    ]))
    .unwrap();
    let parts = json!([
        {"name":"other","solids":8},
        {"name":"panel","bounds_mm":[[-3,2,0],[7,6,50]],"volume_mm3":2000,"area_mm2":1480,"solids":1}
    ]);
    validate_outputs(&goals, &json!(["other", "panel"])).unwrap();
    assert!(validate_outputs(&goals, &json!(["other"])).is_err());
    let rows = evaluate(&goals, &parts).unwrap();
    for (row, value) in rows.iter().zip([10., 4., 50., 2000., 1480., 1., 5.4]) {
        assert_eq!(row["actual"], value);
        assert_eq!(row["pass"], true);
        assert_eq!(row["penalty"], 0.);
        assert!(row["max"].is_null());
    }
    assert_eq!(rows[6]["density_g_cm3"], 2.7);
    assert!(evaluate(&goals, &json!([])).is_err());
    assert!(evaluate(&goals, &json!([{"name":"panel"}])).is_err());
}

#[test]
fn fixed_scale_and_roundoff_at_boundaries() {
    let goals =
        parse(json!([{"label":"size","part":"panel","metric":"area_mm2","min":10,"max":20}]))
            .unwrap();
    let result = |a| goals[0].result(a);
    assert_eq!(result(8.)["violation"], "below_min");
    assert_eq!(result(8.)["penalty"], 0.2);
    assert_eq!(result(10. - 1e-10)["pass"], true);
    assert_eq!(result(20. + 1e-10)["pass"], true);
    assert_eq!(result(25.)["violation"], "above_max");
    assert_eq!(result(25.)["penalty"], 0.25);
    assert!(result(f64::MAX)["penalty"].as_f64().unwrap().is_finite());
}

#[test]
fn rejects_ambiguous_bounds_or_density() {
    let count = check("solids");
    for raw in [
        json!([count, count]),
        json!([check("mass_g")]),
        json!([check("missing")]),
    ] {
        assert!(parse(raw).is_err());
    }
    for (key, value) in [
        ("min", Value::Null),
        ("min", json!(-1)),
        ("max", json!(0)),
        ("density_g_cm3", json!(2)),
        ("part", json!("")),
        ("unknown", json!(1)),
    ] {
        let mut c = count.clone();
        c[key] = value;
        assert!(parse(json!([c])).is_err());
    }
    let mut c = check("mass_g");
    c["density_g_cm3"] = json!(0);
    assert!(parse(json!([c])).is_err());
}
