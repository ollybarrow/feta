use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, SQRT_2, TAU};

const TOOL: &str = "sweep_tube";

fn coolant() -> Value {
    json!({
        "name":"tube","outside_mm":18,"wall_mm":2,"tolerance_mm":0.05,
        "path_mm":[[0,0,0],[0,0,80],[105,0,80],[105,90,80]],
        "bend_radii_mm":[24,32]
    })
}

fn near(value: &Value, expected: f64) {
    assert!(
        (value.as_f64().unwrap() - expected).abs() < 1e-8,
        "{value} vs {expected}"
    );
}

fn adopt(s: &mut Session, args: Value) -> Value {
    let revision = s.revision;
    let result = run(s, TOOL, args).unwrap();
    assert_eq!(s.revision, revision);
    assert_eq!(result["revision"], revision);
    let part = &result["part"];
    assert_eq!(part["shape"]["type"], "mesh_buffer");
    assert_eq!(part["material"]["keep_positions"], true);
    let m = &result["measurements"];
    assert_eq!(m["watertight"], true);
    run(s, "put", json!({"part":part,"ifRevision":revision})).unwrap();
    assert_eq!(s.revision, revision + 1);
    let geometry = run(s, "inspect_geometry", json!({})).unwrap();
    let topology = &geometry["parts"][0]["topology"];
    assert_eq!(topology["components"], 1);
    assert_eq!(topology["inconsistent_edges"], 0);
    assert_eq!(topology["inverted_shells"], 0);
    m.clone()
}

fn verify(s: &mut Session, m: &Value, points: Vec<[f64; 3]>) {
    let bound = m["errorBoundMm"].as_f64().unwrap();
    near(&m["toleranceMm"], 0.05);
    assert!(bound > 0. && bound <= 0.05, "{m}");
    let req = json!({"name":"tube","points":points,"unit":"mm","tolerance":0.05});
    let report = run(s, "measure_surface_error", req).unwrap();
    for surface in ["native", "packed"] {
        assert_eq!(report[surface]["pass"], true, "{report}");
        let error = report[surface]["maxErrorMm"].as_f64().unwrap();
        assert!(error <= bound + 1e-8, "{report} {m}");
    }
}

#[test]
fn discover_and_execute_the_catalogue_example() {
    let mut s = Session::default();
    let query = json!({"query":"bend a hollow tube","limit":1,"details":true});
    let hits = run(&mut s, "discover_tools", query).unwrap();
    assert_eq!(hits["ranked"][0], TOOL, "{hits}");
    assert_eq!(hits["groups"]["modelling"][0]["readOnly"], true);
    let info = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    let example = &info["tool"]["inputSchema"]["examples"][0];
    adopt(&mut s, example.clone());
}

// Sample both walls of two quarter tori, independently of mesh subdivision.
// The first arc is in XZ about (24,0,56), the second in XY about (73,32,80).
fn reference_points() -> Vec<[f64; 3]> {
    let mut points = vec![];
    for r in [7., 9.] {
        for i in 0..23 {
            let (sin, cos) = ((i as f64 + 0.37) * TAU / 23.).sin_cos();
            let (u, v) = (r * cos, r * sin);
            points.extend([[u, v, 20.], [50., u, 80. + v], [105. + u, 60., 80. + v]]);
            for j in 0..17 {
                let (s, c) = ((j as f64 + 0.4) * FRAC_PI_2 / 17.).sin_cos();
                points.push([24. - (24. - u) * c, v, 56. + (24. - u) * s]);
                points.push([73. + (32. - u) * s, 32. - (32. - u) * c, 80. + v]);
            }
        }
    }
    points
}

#[test]
fn perpendicular_bends_match_the_cut_list_and_both_exported_walls() {
    let mut s = Session::default();
    let m = adopt(&mut s, coolant());
    let length = 163. + 56. * FRAC_PI_2;
    near(&m["centerlineMm"], length);
    near(&m["boreMm"], 14.);
    for (i, expected) in [56., 49., 58.].into_iter().enumerate() {
        near(&m["straightsMm"][i], expected);
    }
    for (i, radius) in [24., 32.].into_iter().enumerate() {
        let bend = &m["bends"][i];
        near(&bend["radiusMm"], radius);
        near(&bend["angleDeg"], 90.);
        near(&bend["arcMm"], radius * FRAC_PI_2);
    }
    near(&m["bends"][0]["rollDeg"], 0.);
    near(&m["bends"][1]["rollDeg"], 90.);
    near(&m["bends"][1]["startStationMm"], 105. + 24. * FRAC_PI_2);
    near(&m["bends"][1]["centerMm"][0], 73.);
    near(&m["bends"][1]["endMm"][1], 32.);
    let volume = PI * (81. - 49.) * length;
    assert!(
        (m["volumeMm3"].as_f64().unwrap() / volume - 1.).abs() < 0.01,
        "{m}"
    );
    verify(&mut s, &m, reference_points());

    // End centres must be one bore radius from material, even after export.
    let req = json!({"name":"tube","unit":"mm","tolerance":7,"includeSamples":true,
        "points":[[0,0,0],[105,90,80]]});
    let report = run(&mut s, "measure_surface_error", req).unwrap();
    for surface in ["native", "packed"] {
        for i in 0..2 {
            let gap = report[surface]["samples"][i]["errorMm"].as_f64().unwrap();
            assert!((gap - 7.).abs() <= 0.05, "{report}");
        }
    }
}

#[test]
fn oblique_straight_has_open_annular_ends_without_a_bend_radius() {
    let mut s = Session::default();
    let req = json!({"name":"tube","outside_mm":18,"wall_mm":2,"tolerance_mm":0.05,
        "path_mm":[[11,12,13],[71,-18,73]]});
    let m = adopt(&mut s, req);
    near(&m["centerlineMm"], 90.);
    assert_eq!(m["bends"], json!([]));
    let mut points = vec![];
    // (1,-2,-2)/3 is a unit vector perpendicular to the (2,-1,2) axis.
    for r in [7., 8., 9.] {
        let d = r / 3.;
        points.push([11. + d, 12. - 2. * d, 13. - 2. * d]);
        points.push([71. + d, -18. - 2. * d, 73. - 2. * d]);
    }
    verify(&mut s, &m, points);
}

#[test]
fn scalar_radius_trims_a_forty_five_degree_turn() {
    let mut s = Session::default();
    let req = json!({"name":"tube","outside_mm":18,"wall_mm":2,"bend_radius_mm":24,
        "path_mm":[[0,0,0],[80,0,0],[160,80,0]]});
    let m = adopt(&mut s, req);
    near(&m["bends"][0]["angleDeg"], 45.);
    let trim = 24. * (SQRT_2 - 1.);
    let length = 80. * (1. + SQRT_2) - 2. * trim + 24. * FRAC_PI_4;
    near(&m["centerlineMm"], length);
}

#[test]
fn reject_impossible_or_ambiguous_tubes_without_mutation() {
    let mut s = Session::default();
    for (key, value) in [
        ("bend_radii_mm", json!([9, 32])),
        ("bend_radii_mm", json!([60, 50])),
        ("bend_radii_mm", json!([24])),
        ("bend_radius_mm", json!(24)),
        ("wall_mm", json!(9)),
        ("tolerance_mm", json!(1e-10)),
        (
            "path_mm",
            json!([[0, 0, 0], [0, 0, 80], [0, 0, -40], [100, 0, -40]]),
        ),
    ] {
        let mut req = coolant();
        req[key] = value;
        assert!(run(&mut s, TOOL, req.clone()).is_err(), "{req}");
    }
    let crossing = json!({"name":"tube","outside_mm":18,"wall_mm":2,"bend_radius_mm":20,
        "path_mm":[[0,0,0],[100,0,0],[100,100,0],[50,100,0],[50,-50,0]]});
    assert!(run(&mut s, TOOL, crossing).is_err());
    let distant = json!({"name":"tube","outside_mm":18,"wall_mm":8.4,"tolerance_mm":0.25,
        "path_mm":[[1030000.92,1030000.82,1030000.22],[1030187.92,1029998.82,1029847.22]]});
    assert!(run(&mut s, TOOL, distant).is_err());
    assert_eq!(s.revision, 0);
}

#[test]
fn touching_trims_share_one_ring_at_a_hairpin() {
    let mut s = Session::default();
    let req = json!({"name":"tube","outside_mm":18,"wall_mm":2,"bend_radius_mm":20,
        "path_mm":[[0,0,0],[20,0,0],[20,40,0],[0,40,0]]});
    let m = adopt(&mut s, req);
    near(&m["centerlineMm"], 20. * PI);
    assert_eq!(m["straightsMm"], json!([0., 0., 0.]));
    verify(
        &mut s,
        &m,
        vec![[29., 20., 0.], [13., 20., 0.], [20., 20., 7.]],
    );
}
