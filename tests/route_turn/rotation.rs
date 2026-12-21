use super::*;

fn request() -> Value {
    json!({
        "parts":["tip"], "waypoints":[[0,0,0]], "bounds":[[0,0,0],[0,0,0]],
        "clearance":0.001, "fps":1, "duration":1,
        "turn":{"axis":[0,1,0], "pivot":[0,0,0], "angles":[90], "atWaypoints":[90]}
    })
}

#[test]
fn pin_in_the_middle_of_an_arc_forces_a_lift_before_turning() {
    // The two end poses clear the pin, as do the 30 and 32 degree poses.
    let (x, z) = 31.37_f64.to_radians().sin_cos();
    let pin = [0.4 * x, 0., 0.4 * z];
    let tmp = scene(vec![
        block("tip", [0., 0., 0.4], [0.002; 3]),
        block("pin", pin, [0.002; 3]),
    ]);
    let dir = tmp.path();
    let mut input = request();
    write(dir, "go.json", &input);
    run(
        dir,
        "route-motion scene.json go.json --editor -o locked",
        false,
    );
    assert!(!dir.join("locked/model.glb").exists());

    input["bounds"][1][1] = json!(0.05);
    write(dir, "go.json", &input);
    run(dir, "route-motion scene.json go.json -o lift", true);
    let route: Route = serde_json::from_value(read(dir, "lift/route.json")).unwrap();
    assert_eq!(route.rotation_degrees, 90.);
    assert!(route.length >= 0.006);
    let segment = route
        .path
        .windows(2)
        .find(|s| s[0].angle <= 31.37 && s[1].angle > 31.37)
        .unwrap();
    let (a, b) = (segment[0], segment[1]);
    assert_eq!(a.offset, b.offset);
    let height = a.offset[1];
    assert!((0.003..=0.05).contains(&height));
    let time = a.time + (b.time - a.time) * (31.37 - a.angle) / (b.angle - a.angle);
    assert_center(dir, "lift/model.glb", time, "tip", [pin[0], height, pin[2]]);
    assert_center(dir, "lift/model.glb", 1., "tip", [0.4, 0., 0.]);
}

#[test]
fn pure_half_turn_and_return_preserve_the_signed_arc_at_one_fps() {
    let tmp = scene(vec![block("tip", [0., 0., 0.4], [0.02; 3])]);
    let dir = tmp.path();
    let mut input = request();
    input["turn"]["angles"] = json!([-180]);
    input["turn"]["atWaypoints"] = json!([-180, 0]);
    input["waypoints"] = json!([[0, 0, 0], [0, 0, 0]]);
    write(dir, "go.json", &input);
    run(dir, "route-motion scene.json go.json -o spin", true);
    let route: Route = serde_json::from_value(read(dir, "spin/route.json")).unwrap();
    assert_eq!(route.length, 0.);
    assert_eq!(route.rotation_degrees, 360.);
    assert_eq!(route.waypoint_indices.len(), 2);
    let half = route.path[route.waypoint_indices[0]];
    let end = route.path[route.waypoint_indices[1]];
    assert_eq!((half.angle, end.angle), (-180., 0.));
    assert_eq!(end.time, 1.);
    let model = "spin/model.glb";
    assert_center(dir, model, half.time / 2., "tip", [-0.4, 0., 0.]);
    assert_center(dir, model, half.time, "tip", [0., 0., -0.4]);
    assert_center(dir, model, end.time, "tip", [0., 0., 0.4]);
}

#[test]
fn invalid_turn_requests_cannot_fall_back_to_plain_translation() {
    let tmp = scene(vec![block("tip", [0., 0., 0.4], [0.02; 3])]);
    let dir = tmp.path();
    for (i, bad) in [
        json!({"axis":[0,0,0]}),
        json!({"pivot":[0,0]}),
        json!({"angles":[]}),
        json!({"angles":[0,90]}),
        json!({"angles":[90,90]}),
        json!({"angles":[90,181]}),
        json!({"angles":[1,2,3,4,5,6,7,8,90]}),
        json!({"atWaypoints":[45]}),
        json!({"atWaypoints":[90,0]}),
        json!({"atWaypoints":null}),
        json!({"extra":true}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut input = request();
        input["bounds"][1][0] = json!(1.);
        input["waypoints"] = json!([[1, 0, 0]]);
        input["turn"]
            .as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        write(dir, "go.json", &input);
        run(
            dir,
            &format!("route-motion scene.json go.json -o bad{i}"),
            false,
        );
        assert!(!dir.join(format!("bad{i}/model.glb")).exists());
    }
}

#[test]
fn an_oblique_turn_can_be_required_before_the_first_translation() {
    let tmp = scene(vec![block("tip", [0., 0., 0.4], [0.02; 3])]);
    let dir = tmp.path();
    let mut input = request();
    input["bounds"][1][0] = json!(1.);
    input["waypoints"] = json!([[0, 0, 0], [1, 0, 0]]);
    input["turn"] = json!({
        "axis":[3,4,0], "pivot":[0,0,0],
        "angles":[90,-90], "atWaypoints":[90,90]
    });
    write(dir, "go.json", &input);
    run(dir, "route-motion scene.json go.json -o oblique", true);
    let route: Route = serde_json::from_value(read(dir, "oblique/route.json")).unwrap();
    assert_eq!(route.rotation_degrees, 90.);
    assert_eq!(route.length, 1.);
    let ready = route.path[route.waypoint_indices[0]];
    assert_eq!(ready.offset, [0.; 3]);
    assert_eq!(ready.angle, 90.);
    // The radius is perpendicular to (3,4,0), so the rotated tip is given by
    // the cross product of the unit axis with the 400 mm radius.
    let model = "oblique/model.glb";
    assert_center(dir, model, ready.time, "tip", [0.32, -0.24, 0.]);
    assert_center(dir, model, 1., "tip", [1.32, -0.24, 0.]);
}
