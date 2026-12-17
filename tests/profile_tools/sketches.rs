use super::{call, close};
use serde_json::json;
use std::f64::consts::PI;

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
