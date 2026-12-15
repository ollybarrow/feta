use super::*;

fn component(reference: &str, net: &str, at: [f64; 2], drill: f64) -> Value {
    json!({
        "reference":reference,"at_mm":at,"rotation_deg":0,"body_mm":[1.0,1.0,1.0],
        "pads":[{"pin":"1","at_mm":[0,0],"shape":"circle","size_mm":[1,1],"drill_mm":drill,"net":net}]
    })
}

fn board(components: Vec<Value>, traces: Vec<Value>) -> Value {
    json!({"components":components,"traces":traces,"holes":[],"size_mm":[30,20],
        "clearance_mm":0.2,"edge_clearance_mm":0.25})
}

fn wire(net: &str, layer: &str, points: &[[f64; 2]]) -> Value {
    json!({"net":net,"layer":layer,"points_mm":points,"width_mm":0.4})
}

#[test]
fn only_a_plated_pad_connects_front_and_back() {
    let mut plan = board(
        vec![
            component("J1", "Signal", [2., 10.], 0.),
            component("P1", "Signal", [14., 10.], 0.6),
            component("J2", "Signal", [27., 10.], 0.6),
        ],
        vec![
            wire("Signal", "F.Cu", &[[2., 10.], [10., 10.], [14., 10.]]),
            wire("Signal", "B.Cu", &[[14., 10.], [27., 10.]]),
        ],
    );
    let joined = check(&plan).unwrap();
    assert_eq!(joined["pass"], true);
    assert_eq!(joined["nets"][0]["connected"], true);
    assert_eq!(joined["nets"][0]["pads"], json!(["J1.1", "P1.1", "J2.1"]));

    plan["components"][1]["pads"][0]["drill_mm"] = json!(0.);
    let broken = check(&plan).unwrap();
    assert_eq!(broken["nets"][0]["connected"], false);
    assert_eq!(
        broken["nets"][0]["groups"],
        json!([["J1.1", "P1.1"], ["J2.1"]])
    );
    assert!(broken["warnings"].to_string().contains("disconnected"));
}

#[test]
fn layer_and_net_both_matter_at_trace_crossings() {
    let mut plan = board(
        vec![
            component("J1", "A", [2., 10.], 0.),
            component("J2", "B", [10., 2.], 0.6),
        ],
        vec![
            wire("A", "F.Cu", &[[2., 10.], [25., 10.]]),
            wire("B", "B.Cu", &[[10., 2.], [10., 15.]]),
        ],
    );
    assert_eq!(check(&plan).unwrap()["pass"], true);
    plan["traces"][1]["layer"] = json!("F.Cu");
    plan["clearance_mm"] = json!(0.);
    let clash = check(&plan).unwrap();
    assert_eq!(clash["violation_count"], 1);
    assert!(clash["warnings"].to_string().contains("short"));
    plan["traces"][1]["net"] = json!("A");
    plan["components"][1]["pads"][0]["net"] = json!("A");
    assert_eq!(check(&plan).unwrap()["pass"], true);
}

#[test]
fn detects_isolated_track_even_when_pads_are_connected() {
    let plan = board(
        vec![
            component("J1", "N", [2., 10.], 0.),
            component("J2", "N", [10., 10.], 0.),
        ],
        vec![
            wire("N", "F.Cu", &[[2., 10.], [10., 10.]]),
            wire("N", "F.Cu", &[[13., 10.], [20., 10.], [23., 11.]]),
        ],
    );
    let report = check(&plan).unwrap();
    assert_eq!(report["nets"][0]["isolated_copper"], 1);
    assert_eq!(report["nets"][0]["connected"], false);
    assert_eq!(report["violation_count"], 1);
}

#[test]
fn geometric_clearance_is_measured_from_the_copper_edges() {
    let mut plan = board(
        vec![
            component("J1", "A", [0.75, 10.], 0.),
            component("J2", "B", [1.95, 10.], 0.),
        ],
        vec![],
    );
    assert_eq!(check(&plan).unwrap()["pass"], true);
    plan["components"][1]["at_mm"] = json!([1.90, 10.]);
    let near = check(&plan).unwrap();
    assert!(near["warnings"].to_string().contains("0.1500 mm"));
    plan["components"][0]["at_mm"] = json!([0.7, 10.]);
    assert!(check(&plan).unwrap()["warnings"]
        .to_string()
        .contains("board edge"));
}

#[test]
fn rotated_footprints_transform_both_pad_centres_and_ovals() {
    let mut pad = component("J1", "N", [8., 8.], 0.);
    pad["rotation_deg"] = json!(90.);
    pad["pads"][0]["at_mm"] = json!([3., 0.]);
    pad["pads"][0]["shape"] = json!("oval");
    pad["pads"][0]["size_mm"] = json!([4., 1.]);
    let mut plan = board(vec![pad], vec![wire("N", "F.Cu", &[[8., 3.1], [8., 1.]])]);
    assert_eq!(check(&plan).unwrap()["pass"], true);
    plan["traces"][0]["points_mm"] = json!([[7.35, 3.1], [7.35, 1.]]);
    assert_eq!(check(&plan).unwrap()["nets"][0]["connected"], false);
    plan["components"][0]["pads"][0]["shape"] = json!("rect");
    assert_eq!(check(&plan).unwrap()["pass"], true);
}

#[test]
fn mounting_holes_and_overlapping_drills_are_detected() {
    let mut plan = board(vec![component("J1", "N", [10., 10.], 0.6)], vec![]);
    plan["holes"] = json!([{"at_mm":[11.,10.],"diameter_mm":1.8}]);
    let report = check(&plan).unwrap();
    assert_eq!(report["violation_count"], 2);
    assert!(report["warnings"].to_string().contains("drill at J1.1"));
}

#[test]
fn closest_diagonal_clearance_and_thin_rotated_body_overlap() {
    let a = Frame::new([3., 3.], 0.).land([2., 2.], false);
    let b = Frame::new([7., 8.], 0.).land([2., 2.], true);
    assert!((a.gap(b) - 4.).abs() < EPS);
    assert!((b.gap(a) - 4.).abs() < EPS);
    let mut c = component("J1", "", [6., 9.], 0.);
    c["rotation_deg"] = json!(45.);
    c["body_mm"] = json!([8., 1., 1.]);
    let plan = board(vec![c, component("J2", "", [8., 7.], 0.)], vec![]);
    let report = check(&plan).unwrap();
    assert_eq!(report["violation_count"], 1);
    assert!(report["warnings"].to_string().contains("overlap"));
    assert_eq!(report["nets"], json!([]));
}

#[test]
fn message_truncation_does_not_suppress_checks() {
    let mut plan = board(vec![], vec![]);
    plan["holes"] = Value::Array(vec![json!({"at_mm":[10.,10.],"diameter_mm":1.}); 25]);
    let report = check(&plan).unwrap();
    assert_eq!(report["violation_count"], 300);
    assert_eq!(
        report["warnings"].as_array().unwrap().len(),
        MAX_WARNINGS + 1
    );
    assert!(report["warnings"][MAX_WARNINGS]
        .as_str()
        .unwrap()
        .contains("omitted"));
}

#[test]
fn unused_pads_are_isolated_copper() {
    let mut c = component("J1", "", [5., 5.], 0.);
    let mut second = c["pads"][0].clone();
    second["pin"] = json!("2");
    second["at_mm"] = json!([1., 0.]);
    c["pads"].as_array_mut().unwrap().push(second);
    let report = check(&board(vec![c], vec![])).unwrap();
    assert_eq!(report["violation_count"], 1);
    assert!(report["warnings"].to_string().contains("short"));
    assert_eq!(report["nets"], json!([]));
}

#[test]
fn dense_board_budget_produces_an_error_instead_of_a_partial_report() {
    let points: Vec<_> = (0..3000).map(|i| [5., 1. + (i as f64) * 0.005]).collect();
    let mut plan = board(vec![], vec![wire("N", "F.Cu", &points)]);
    plan["clearance_mm"] = json!(0.);
    plan["traces"][0]["width_mm"] = json!(0.02);
    assert!(check(&plan).unwrap_err().contains("budget"));
}
