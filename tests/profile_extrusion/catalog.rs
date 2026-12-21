use super::{json, run, Session, TOOL};

#[test]
fn every_profile_example_extrudes_with_the_expected_net_area() {
    let mut session = Session::default();
    let catalog = run(&mut session, "discover_tools", json!({"group":"profiles"})).unwrap();
    let profiles = catalog["groups"]["profiles"].as_array().unwrap();
    assert!(profiles.len() >= 32);
    for (i, name) in profiles.iter().enumerate() {
        let name = name.as_str().unwrap();
        let lookup = run(&mut session, "discover_tools", json!({"name":name})).unwrap();
        let example = &lookup["tool"]["inputSchema"]["examples"][0];
        let sketch = run(&mut session, name, example.clone()).unwrap();
        let section = &sketch["feature"]["resolved"];
        let depth: f64 = if i % 2 == 0 { 6. } else { -6. };
        let args = json!({"name":name,"sketch":section,"distance_mm":depth,"tolerance_mm":0.01});
        let result = run(&mut session, TOOL, args).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let measurements = &result["measurements"];
        assert_eq!(measurements["watertight"], true, "{name}");
        assert_eq!(
            measurements["holeCount"],
            section["holes"].as_array().unwrap().len(),
            "{name}"
        );
        let area = measurements["volumeMm3"].as_f64().unwrap() / depth.abs();
        let expected = sketch["measurements"]["area_mm2"].as_f64().unwrap();
        let perimeter = sketch["measurements"]["perimeter_mm"].as_f64().unwrap();
        assert!(
            (area - expected).abs() <= 0.01 * perimeter,
            "{name}: {area} vs {expected}"
        );
    }
    assert_eq!(session.revision, 0);
}
