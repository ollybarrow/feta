#[path = "revolve_profile/oblique.rs"]
mod oblique;

use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const TOOL: &str = "revolve_profile";

fn roller() -> Value {
    json!({
        "name":"roller","profile_mm":[[0,5],[0,25],[20,25],[20,5]],
        "fillets_mm":[0,3,4,0],"tolerance_mm":0.01
    })
}

fn adopt(s: &mut Session, args: Value) -> Value {
    let before = s.revision;
    let result = run(s, TOOL, args).unwrap();
    assert_eq!(s.revision, before);
    assert_eq!(result["revision"], before);
    let part = &result["part"];
    assert_eq!(part["shape"]["type"], "lathe");
    assert_eq!(part["material"]["keep_positions"], true);
    let m = &result["measurements"];
    assert_eq!(m["watertight"], true);
    assert_eq!(m["segments"], part["shape"]["segments"]);
    let limit = m["errorBoundMm"].as_f64().unwrap();
    assert!(limit > 0. && limit <= 0.01, "{m}");
    run(s, "put", json!({"part":part,"ifRevision":before})).unwrap();
    assert_eq!(s.revision, before + 1);
    let geometry = run(s, "inspect_geometry", json!({})).unwrap();
    let topology = &geometry["parts"][0]["topology"];
    assert_eq!(topology["components"], 1);
    assert_eq!(topology["inconsistent_edges"], 0);
    assert_eq!(topology["inverted_shells"], 0);
    result
}

// The roller's R3 and R4 rounds are quarter circles centred at (3,22) and
// (16,21) mm. Sample independently of the mesh's station and angle counts.
fn roller_points() -> Vec<[f64; 3]> {
    let mut points = vec![];
    for i in 0..71 {
        let (sin, cos) = ((i as f64 + 0.37) * TAU / 71.).sin_cos();
        let mut sample = |y: f64, r: f64| points.push([r * cos, y, r * sin]);
        sample(10., 5.);
        sample(10., 25.);
        sample(0., 15.);
        sample(20., 15.);
        for j in 0..=30 {
            let (s, c) = (j as f64 * FRAC_PI_2 / 30.).sin_cos();
            sample(3. - 3. * s, 22. + 3. * c);
            sample(16. + 4. * s, 21. + 4. * c);
        }
    }
    points
}

#[test]
fn discover_and_measure_rounded_bored_roller_in_both_windings() {
    let mut s = Session::default();
    let query = json!({"query":"turned pulley","limit":1,"details":true});
    let hits = run(&mut s, "discover_tools", query).unwrap();
    assert_eq!(hits["ranked"][0], TOOL, "{hits}");
    assert_eq!(hits["groups"]["modelling"][0]["readOnly"], true);

    // Integrate squared outside radius over the straight and rounded bands.
    // For each round of size a, r(t) = 25 - a + sqrt(a² - t²), 0 <= t <= a.
    let band = |a: f64| {
        let r = 25. - a;
        r * r * a + r * a * a * FRAC_PI_2 + 2. * a.powi(3) / 3.
    };
    let volume = PI * (13. * 25. * 25. + band(3.) + band(4.) - 20. * 5. * 5.);
    for reverse in [false, true] {
        let mut args = roller();
        if reverse {
            for key in ["profile_mm", "fillets_mm"] {
                args[key].as_array_mut().unwrap().reverse();
            }
        }
        let mut session = Session::default();
        let result = adopt(&mut session, args);
        assert_eq!(result["part"]["shape"]["closed"], true);
        let m = &result["measurements"];
        assert!(
            (m["volumeMm3"].as_f64().unwrap() - volume).abs() < volume * 0.001,
            "{m}"
        );
        let samples =
            json!({"name":"roller","points":roller_points(),"unit":"mm","tolerance":0.01});
        let report = run(&mut session, "measure_surface_error", samples).unwrap();
        for surface in ["native", "packed"] {
            assert_eq!(report[surface]["pass"], true, "{report}");
            assert!(
                report[surface]["maxErrorMm"].as_f64().unwrap()
                    <= m["errorBoundMm"].as_f64().unwrap() + 1e-8,
                "{report} {m}"
            );
        }
    }
}

#[test]
fn pole_to_pole_cylinder_has_metric_source_and_revision_guard() {
    let mut s = Session::default();
    let req = json!({"name":"journal","axis":[2,0,0],"origin_mm":[2,4,-1],
        "profile_mm":[[12,0],[12,8],[0,8],[0,0]],"ifRevision":0});
    let result = adopt(&mut s, req.clone());
    let shape = &result["part"]["shape"];
    assert_eq!(shape["closed"], false);
    assert_eq!(shape["origin"], json!([0.002, 0.004, -0.001]));
    let m = &result["measurements"];
    let volume = PI * 8. * 8. * 12.;
    assert!(
        (m["volumeMm3"].as_f64().unwrap() - volume).abs() < volume * 0.002,
        "{m}"
    );
    for (i, target) in [[2., -4., -9.], [14., 12., 7.]].into_iter().enumerate() {
        for (j, expected) in target.into_iter().enumerate() {
            assert!(
                (m["boundsMm"][i][j].as_f64().unwrap() - expected).abs() <= 0.01,
                "{m}"
            );
        }
    }
    let err = run(&mut s, TOOL, req).unwrap_err();
    assert_eq!(err.code, "revision_conflict");
    assert_eq!(s.revision, 1);
}

#[test]
fn adjacent_tangent_rounds_share_one_station_but_must_never_overlap() {
    let mut s = Session::default();
    let mut req = json!({"name":"rim","profile_mm":[[0,4],[0,12],[4,12],[4,4]],
        "fillets_mm":[0,2,2,0]});
    let valid = adopt(&mut s, req.clone());
    let profile = valid["part"]["shape"]["profile"].as_array().unwrap();
    let shared = profile.iter().filter(|p| {
        (p[0].as_f64().unwrap() - 0.002).abs() < 1e-12
            && (p[1].as_f64().unwrap() - 0.012).abs() < 1e-12
    });
    assert_eq!(shared.count(), 1);
    let before = s.scene();
    req["fillets_mm"][1] = json!(2.1);
    assert!(run(&mut s, TOOL, req).is_err());
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn malformed_sections_and_unattainable_tolerance_do_not_produce_parts() {
    let mut s = Session::default();
    let mut bare = roller();
    bare.as_object_mut().unwrap().remove("fillets_mm");
    for (key, value) in [
        ("profile_mm", json!([[0, 2], [10, 2]])),
        ("profile_mm", json!([[0, 2], [10, 9], [0, 9], [10, 2]])),
        ("profile_mm", json!([[0, 2], [10, 9], [0, 8], [12, 2]])),
        ("profile_mm", json!([[0, 0], [0, 8], [10, 8], [10, 1]])),
        ("profile_mm", json!([[0, 3], [0, 8], [10, 0], [10, 3]])),
        ("profile_mm", json!([[0, -1], [0, 8], [10, 8], [10, 3]])),
        ("profile_mm", json!([[0, 3], [0, 8], [0, 8], [10, 3]])),
        ("fillets_mm", json!([1, 1])),
        ("fillets_mm", json!([0, -1, 0, 0])),
        ("fillets_mm", json!([0, 22, 0, 0])),
        ("axis", json!([0, 0, 0])),
        ("tolerance_mm", json!(0)),
        ("tolerance_mm", json!(0.00000001)),
    ] {
        let mut args = bare.clone();
        args[key] = value;
        assert!(run(&mut s, TOOL, args.clone()).is_err(), "{args}");
    }
    assert_eq!(s.revision, 0);
}

#[test]
fn full_rounds_meet_the_axis_at_exact_poles() {
    let mut profile = [[0, 0], [0, 10], [30, 10], [30, 0]];
    for _ in 0..2 {
        let result = adopt(
            &mut Session::default(),
            json!({
                "name":"capsule","profile_mm":profile,"fillets_mm":[0,10,10,0]
            }),
        );
        let p = result["part"]["shape"]["profile"].as_array().unwrap();
        assert_eq!(p.first().unwrap()[1], 0.);
        assert_eq!(p.last().unwrap()[1], 0.);
        profile.reverse();
    }
}
