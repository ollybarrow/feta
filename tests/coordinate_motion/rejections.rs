use super::*;

fn reject(dir: &Path, request: &Value) {
    write(dir, "go.json", request);
    run(
        dir,
        "coordinate-motion scene.json go.json -o rejected",
        false,
    );
    assert!(!dir.join("rejected").exists());
}

#[test]
fn opposite_endpoints_cannot_be_swapped_in_one_step_or_by_waiting() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut plan = request();
    // A simultaneous move swaps the cubes through each other, and letting
    // either one travel first would move it onto the parked cube.
    plan["payloads"][0]["waypoints"] = json!([{"offset":[0.5,0,-0.5],"frames":1}]);
    plan["payloads"][1]["waypoints"] = json!([{"offset":[-0.5,0,0.5],"frames":1}]);
    reject(dir, &plan);
}

#[test]
fn sweep_includes_the_cap_and_all_stationary_parts_by_default() {
    let tmp = fixture();
    let dir = tmp.path();
    let mut scene = read(dir, "scene.json");
    // Only the upper red part crosses this stop, between its first two keys.
    scene["parts"]
        .as_array_mut()
        .unwrap()
        .push(block("stop", [-0.25, 0.23, 0.]));
    write(dir, "scene.json", &scene);
    let mut plan = request();
    plan["payloads"][0]["waypoints"][0]["frames"] = json!(2);
    reject(dir, &plan);
    plan["obstacles"] = json!([]);
    write(dir, "go.json", &plan);
    run(
        dir,
        "coordinate-motion scene.json go.json -o selected",
        true,
    );
    assert!(!dir.join("selected/review.html").exists());
}

#[test]
fn invalid_selections_and_timing_leave_no_schedule() {
    let tmp = fixture();
    for (pointer, value) in [
        ("/payloads/0/id", json!("South")),
        ("/payloads/0/parts", json!(["Blue"])),
        ("/payloads/0/parts", json!(["absent"])),
        ("/payloads/1/waypoints", json!([])),
        ("/payloads/0/waypoints/0/frames", json!(0)),
        ("/payloads/0/waypoints/0/frames", json!(1.5)),
        ("/payloads/1/waypoints/0/offset", json!([0, 0, 0])),
        ("/fps", json!(0)),
        ("/probe", json!(0.001)),
        ("/clearance", json!(-0.01)),
    ] {
        let mut plan = request();
        *plan.pointer_mut(pointer).unwrap() = value;
        reject(tmp.path(), &plan);
    }
    let mut plan = request();
    plan["obstacles"] = json!(["Blue"]);
    reject(tmp.path(), &plan);
}
