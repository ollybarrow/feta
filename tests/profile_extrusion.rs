#[path = "profile_extrusion/catalog.rs"]
mod catalog;

use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::f64::consts::PI;

const TOOL: &str = "extrude_profile";

fn build(args: Value) -> Session {
    let mut s = Session::default();
    let proposal = run(&mut s, TOOL, args).unwrap();
    assert_eq!(s.revision, 0);
    assert_eq!(proposal["revision"], 0);
    assert_eq!(proposal["part"]["shape"]["type"], "profile_extrusion");
    assert!(proposal["measurements"].is_object());
    let put = json!({"part":proposal["part"],"ifRevision":proposal["revision"]});
    run(&mut s, "put", put).unwrap();
    s
}

fn check_solid(s: &mut Session, expected_mm3: f64) -> Value {
    let mut geometry = run(s, "inspect_geometry", json!({})).unwrap();
    let part = geometry["parts"][0].take();
    assert_eq!(part["watertight"], true, "{part}");
    let topology = &part["topology"];
    assert_eq!(topology["components"], 1);
    assert_eq!(topology["inverted_shells"], 0);
    assert_eq!(topology["inconsistent_edges"], 0);
    let mm3 = part["volumeM3"].as_f64().unwrap() * 1e9;
    assert!((mm3 - expected_mm3).abs() < expected_mm3 * 0.001, "{part}");
    part
}

#[test]
fn discover_and_extrude_resolved_flange_in_reverse_on_xz() {
    let mut empty = Session::default();
    let query = json!({"query":"extrude profile","limit":1,"details":true});
    let hits = run(&mut empty, "discover_tools", query).unwrap();
    assert_eq!(hits["ranked"][0], TOOL, "{hits}");
    assert_eq!(hits["groups"]["modelling"][0]["readOnly"], true);
    let dims = json!({
        "plane":"xz","origin_mm":[2,3,4],"width_mm":62,"height_mm":50,
        "bore_mm":28,"pitch_u_mm":48,"pitch_v_mm":36,"hole_mm":6
    });
    let flange = run(&mut empty, "profile_flange", dims).unwrap();
    let mut s =
        build(json!({"name":"mount","sketch":flange["feature"]["resolved"],"distance_mm":-8}));
    let area = flange["measurements"]["area_mm2"].as_f64().unwrap();
    let part = check_solid(&mut s, area * 8.);
    for (bound, expected) in [(0, [-29., -5., -21.]), (1, [33., 3., 29.])] {
        for (i, mm) in expected.into_iter().enumerate() {
            let value = part["bounds"][bound][i].as_f64().unwrap();
            assert!((value * 1000. - mm).abs() < 1e-5, "{part}");
        }
    }
}

#[test]
fn sparse_edits_convert_only_supplied_dimensions_and_keep_slot_angle() {
    let mut s = build(json!({
        "name":"bracket","distance_mm":5,"plane":"yz","origin_mm":[4,0,0],
        "profile":{"type":"rectangle","size_mm":[60,40],"radius_mm":2}
    }));
    let edit = json!({"name":"bracket","changes":{"unit":"cm","shape":{
        "profile":{"radius":0.5},"distance":1,
        "holes":[{"type":"slot","center":[1,0],"length":2,"width":0.6,"angle_deg":90}]
    }}});
    run(&mut s, "edit", edit).unwrap();
    let shape = &s.inspect(Some("bracket")).unwrap()["source"]["shape"];
    assert_eq!(shape["profile"]["size"], json!([0.06, 0.04]));
    assert_eq!(shape["origin"][0], 0.004);
    assert_eq!(shape["profile"]["radius"], 0.005);
    assert_eq!(shape["holes"][0]["center"][0], 0.01);
    assert_eq!(shape["holes"][0]["angle_deg"], 90.);
    let area = 60. * 40. - (4. - PI) * 25. - (14. * 6. + PI * 9.);
    check_solid(&mut s, area * 10.);
    let samples = json!({"name":"bracket","unit":"mm","tolerance":0.02,
        "points":[[9,10,10],[9,10,-10],[9,7,0],[9,13,0],[4,25,0],[14,25,0]]});
    let report = run(&mut s, "measure_surface_error", samples).unwrap();
    assert_eq!(report["pass"], true, "{report}");
}

#[test]
fn packed_plate_matches_analytic_rim_bores_and_slot_ends() {
    let mut holes = vec![json!({"type":"circle","radius_mm":21})];
    let mut points = Vec::new();
    // Sample every curved edge at mid-depth so a sealed cap cannot pass.
    let mut arc = |x: f64, y: f64, r: f64, start: f64, sweep: f64, n: usize| {
        for i in 0..n {
            let a = (start + sweep * i as f64 / n as f64).to_radians();
            points.push([x + r * a.cos(), y + r * a.sin(), 3.]);
        }
    };
    arc(0., 0., 21., 0., 360., 1440);
    for (x, y, start) in [
        (1., 1., 0.),
        (-1., 1., 90.),
        (-1., -1., 180.),
        (1., -1., 270.),
    ] {
        arc(x * 48., y * 16., 32., start, 90., 360);
        arc(x * 55., y * 27., 3.5, 0., 360., 720);
        holes.push(json!({"type":"circle","radius_mm":3.5,"center_mm":[x*55.,y*27.]}));
    }
    for y in [-34., 34.] {
        arc(8., y, 4., -90., 180., 360);
        arc(-8., y, 4., 90., 180., 360);
        holes.push(json!({"type":"slot","center_mm":[0,y],"length_mm":24,"width_mm":8}));
    }
    let mut s = build(json!({
        "name":"plate","distance_mm":6,"tolerance_mm":0.010,"holes":holes,
        "profile":{"type":"rectangle","size_mm":[160,96],"radius_mm":32}
    }));
    let area = 160. * 96.
        - (4. - PI) * 32. * 32.
        - PI * (21. * 21. + 4. * 3.5 * 3.5)
        - 2. * (16. * 8. + PI * 16.);
    check_solid(&mut s, 6. * area);
    let file = run(&mut s, "export", json!({"format":"glb"})).unwrap();
    let req = json!({"name":"plate","unit":"mm","tolerance":0.01,"points":points,
        "glbBase64":file["dataBase64"]});
    let report = run(&mut Session::default(), "measure_surface_error", req).unwrap();
    assert_eq!(report["pointCount"], 7200);
    assert_eq!(report["delivered"]["pass"], true, "{report}");
}

#[test]
fn reject_invalid_sections_and_never_commit_a_bad_edit() {
    let mut s = Session::default();
    let valid = json!({"name":"lug","distance_mm":4,"profile":{
        "type":"polygon","points_mm":[[0,0],[20,0],[20,10],[0,10]]}});
    for (key, value) in [
        ("distance_mm", json!(0)),
        ("tolerance_mm", json!(0)),
        ("plane", json!("yx")),
        ("sketch", json!({"profile":valid["profile"]})),
        ("profile", json!({"type":"circle","radius":1})),
        ("profile", json!({"type":"circle","radius_mm":-1})),
        (
            "profile",
            json!({"type":"rectangle","size_mm":[10,8],"radius_mm":5}),
        ),
        (
            "profile",
            json!({"type":"polygon","points_mm":[[0,0],[4,4],[0,4],[4,0]]}),
        ),
        (
            "holes",
            json!([{"type":"circle","radius_mm":2,"center_mm":[25,5]}]),
        ),
        (
            "holes",
            json!([{"type":"circle","radius_mm":3,"center_mm":[10,5]},
                        {"type":"circle","radius_mm":3,"center_mm":[12,5]}]),
        ),
    ] {
        let mut args = valid.clone();
        args[key] = value;
        assert!(run(&mut s, TOOL, args.clone()).is_err(), "{args}");
    }
    assert_eq!(s.revision, 0);
    let mut s = build(valid);
    let before = s.scene();
    let bad = json!({"name":"lug","changes":{"unit":"mm","shape":{"distance":0}}});
    assert!(run(&mut s, "edit", bad).is_err());
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn editing_tolerance_rebuilds_curves_from_the_original_radius() {
    let mut s = build(json!({"name":"roller","distance_mm":10,"tolerance_mm":0.2,
        "profile":{"type":"circle","radius_mm":15}}));
    let points: Vec<_> = (0..360)
        .map(|degree| {
            let (sin, cos) = (degree as f64).to_radians().sin_cos();
            [15. * cos, 15. * sin, 5.]
        })
        .collect();
    let samples = json!({"name":"roller","unit":"mm","tolerance":0.01,"points":points});
    let before = run(&mut s, "measure_surface_error", samples.clone()).unwrap();
    assert_eq!(before["native"]["pass"], false, "{before}");
    let edit = json!({"name":"roller","ifRevision":before["revision"],
        "changes":{"unit":"mm","shape":{"tolerance":0.005}}});
    run(&mut s, "edit", edit).unwrap();
    let after = run(&mut s, "measure_surface_error", samples).unwrap();
    assert_eq!(after["pass"], true, "{after}");
    check_solid(&mut s, PI * 15. * 15. * 10.);
}
