use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::f64::consts::PI;

fn call(op: &str, args: Value) -> Value {
    let mut session = Session::default();
    let result = run(&mut session, op, args).unwrap_or_else(|e| panic!("{op} failed: {e:?}"));
    assert_eq!(session.revision, 0);
    result
}

fn close(actual: &Value, expected: f64) {
    assert!(
        (actual.as_f64().unwrap() - expected).abs() < 1e-8,
        "{actual} vs {expected}"
    );
}

#[test]
fn sections_report_net_area_and_every_cut_edge() {
    let beam = call(
        "profile_i_beam",
        json!({"width_mm":40,"height_mm":80,"web_mm":4,"flange_mm":6}),
    );
    close(&beam["measurements"]["area_mm2"], 2. * 40. * 6. + 4. * 68.);
    close(&beam["measurements"]["perimeter_mm"], 312.);
    let tube = call(
        "profile_box_tube",
        json!({"width_mm":50,"height_mm":30,"wall_mm":2}),
    );
    close(&tube["measurements"]["area_mm2"], 50. * 30. - 46. * 26.);
    close(
        &tube["measurements"]["perimeter_mm"],
        2. * (50. + 30. + 46. + 26.),
    );
    let fins = call(
        "profile_heat_sink",
        json!({"width_mm":40,"base_mm":3,"fin_height_mm":15,"fin_mm":2,"fins":6}),
    );
    close(&fins["measurements"]["area_mm2"], 40. * 3. + 6. * 15. * 2.);
}

#[test]
fn regenerated_sketch_replaces_an_existing_profile_without_losing_the_extrusion() {
    let first = call(
        "profile_ellipse",
        json!({"id":"datum","width_mm":16,"height_mm":10}),
    );
    let second = call(
        "profile_flange",
        json!({
            "id":"mount","origin_mm":[1,2,3],"plane":"xz","design":first["design"],
            "width_mm":62,"height_mm":50,"bore_mm":28,"pitch_u_mm":48,"pitch_v_mm":36,"hole_mm":6
        }),
    );
    assert_eq!(second["design"]["features"].as_array().unwrap().len(), 2);
    close(
        &second["measurements"]["area_mm2"],
        62. * 50. - PI * (14. * 14. + 4. * 3. * 3.),
    );
    close(
        &second["measurements"]["perimeter_mm"],
        2. * (62. + 50.) + PI * (28. + 4. * 6.),
    );
    assert_eq!(
        second["feature"]["resolved"]["holes"][1]["center_mm"],
        json!([-24., -18.])
    );
    let body = call(
        "extrude",
        json!({"design":second["design"],"feature":{"id":"pad","sketch":"mount","distance_mm":8}}),
    );
    let mut recipe = second["recipe"].clone();
    assert!(recipe["args"].get("design").is_none());
    recipe["args"]["bore_mm"] = json!(30);
    let changed = call(recipe["op"].as_str().unwrap(), recipe["args"].clone());
    let edited = call(
        "edit_feature",
        json!({
            "design":body["design"],
            "edits":[{"op":"replace","id":"mount","feature":changed["feature"]["resolved"]}]
        }),
    );
    let history = call("cad_history", json!({"design":edited["design"]}));
    let sketch = &history["features"][1]["resolved"];
    assert_eq!(sketch["plane"], "xz");
    assert_eq!(sketch["origin_mm"], json!([1., 2., 3.]));
    close(&sketch["holes"][0]["radius_mm"], 15.);
    assert_eq!(history["features"][2]["depends_on"], json!(["mount"]));
    assert_eq!(history["outputs"], json!(["pad"]));
}

#[test]
fn chorded_slot_and_hexagonal_voids_have_expected_area() {
    let slot = call("profile_rounded_slot", json!({"length_mm":36,"width_mm":8}));
    // The two half circles together make an inscribed 72-gon.
    let expected = 28. * 8. + 36. * 4. * 4. * (PI / 36.).sin();
    close(&slot["measurements"]["area_mm2"], expected);
    let panel = call(
        "profile_honeycomb",
        json!({"rows":3,"columns":5,"cell_mm":8,"web_mm":1.5,"border_mm":3}),
    );
    let width = 4. * 9.5 * 3_f64.sqrt() / 2. + 2. * (8. / 3_f64.sqrt() + 3.);
    let height = 2.5 * 9.5 + 8. + 6.;
    let cut = 3_f64.sqrt() / 2. * 8. * 8.;
    close(
        &panel["measurements"]["area_mm2"],
        width * height - 15. * cut,
    );
    assert_eq!(
        panel["feature"]["resolved"]["holes"]
            .as_array()
            .unwrap()
            .len(),
        15
    );
}

#[test]
fn gear_and_rack_share_module_and_tooth_dimensions() {
    for teeth in [18, 24, 64] {
        let gear = call(
            "profile_involute_gear",
            json!({"teeth":teeth,"module_mm":2,"bore_mm":10}),
        );
        let points: Vec<[f64; 2]> =
            serde_json::from_value(gear["feature"]["resolved"]["profile"]["points_mm"].clone())
                .unwrap();
        assert!(points.len() <= 1024);
        let radii: Vec<f64> = points.iter().map(|[u, v]| u.hypot(*v)).collect();
        let pitch = teeth as f64;
        let tips = radii
            .iter()
            .filter(|&&r| (r - pitch - 2.).abs() < 1e-9)
            .count();
        assert_eq!(tips, 3 * teeth);
        close(
            &json!(radii.into_iter().fold(f64::INFINITY, f64::min)),
            pitch - 2.5,
        );
    }
    let rack = call(
        "profile_rack",
        json!({"rack_teeth":10,"module_mm":2,"backing_mm":6}),
    );
    let points = &rack["feature"]["resolved"]["profile"]["points_mm"];
    close(&points[0][0], -10. * PI);
    close(&points[1][0], 10. * PI);
    close(&points[2][1], -2.5);
    close(&points[4][1], 2.);
}

#[test]
fn invalid_counts_overlaps_and_degenerate_sections_are_rejected() {
    let mut session = Session::default();
    for (op, args) in [
        (
            "profile_ellipse",
            json!({"width_mm":10,"height_mm":4,"origin_mm":[1,2,{"$add":[1,2]}]}),
        ),
        (
            "profile_channel",
            json!({"width_mm":8,"height_mm":10,"web_mm":2,"flange_mm":5}),
        ),
        (
            "profile_box_tube",
            json!({"width_mm":12,"height_mm":8,"wall_mm":4}),
        ),
        ("profile_rounded_slot", json!({"length_mm":3,"width_mm":4})),
        (
            "profile_arc_slot",
            json!({"radius_mm":10,"width_mm":5,"sweep_deg":350}),
        ),
        (
            "profile_eye_lug",
            json!({"head_mm":20,"bore_mm":19.99,"base_width_mm":34,"base_height_mm":5,"center_height_mm":24}),
        ),
        (
            "profile_flange",
            json!({"width_mm":60,"height_mm":48,"bore_mm":36,"pitch_u_mm":20,"pitch_v_mm":20,"hole_mm":6}),
        ),
        (
            "profile_honeycomb",
            json!({"rows":999999,"columns":2,"cell_mm":2,"web_mm":1,"border_mm":1}),
        ),
        (
            "profile_involute_gear",
            json!({"teeth":24,"module_mm":2,"bore_mm":44}),
        ),
        (
            "profile_spiral",
            json!({"inner_radius_mm":5,"width_mm":1,"pitch_mm":1,"turns":3}),
        ),
        (
            "profile_regular_polygon",
            json!({"sides":4.5,"across_flats_mm":16}),
        ),
        ("profile_ellipse", json!({"width_mm":10,"height_mm":-2})),
        (
            "profile_ellipse",
            json!({"width_mm":10,"height_mm":4,"plane":"yx"}),
        ),
    ] {
        assert!(run(&mut session, op, args).is_err(), "{op}");
    }
    assert_eq!(session.revision, 0);
}
