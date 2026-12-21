use super::*;

fn rig(max_lift: f64) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let scene = json!({"version":1,"name":"Arm","parts":[
        {"name":"Beam","shape":{"type":"box","size":[1,0.02,0.02],"center":[0.5,0,0]}},
        {"name":"Motor","shape":{"type":"box","size":[0.05,0.05,0.05],"center":[-1,0,0]}},
        {"name":"Post","shape":{"type":"box","size":[0.04,0.04,0.08],"center":[0.7,0,0]}}
    ]});
    // Drive the arm's parent from another branch with a reversed 2:1 coupling.
    // The motor must return to zero at 0.8 s before the sweep ends.
    let spec = json!({"controls":["swing","motor"],"plan":{
        "name":"Sweep","duration":1,"fps":8,"joints":[
            {"id":"swing","kind":"hinge","axis":[0,0,1],"pivot":[0,0,0],"parent":"rise",
             "parts":["Beam"],"keys":[[0,-60],[1,60]],"ease":"smooth","limits":[-60,60]},
            {"id":"rise","kind":"slider","axis":[0,0,1],"limits":[0,max_lift],
             "drive":{"joint":"motor","ratio":-2}},
            {"id":"motor","kind":"slider","axis":[0,0,1],"parts":["Motor"],
             "keys":[[0,0],[0.8,0],[1,0]],"limits":[-0.2,0]}
        ],"checks":[{"kind":"clearance","a":["Beam"],"b":["Post"],"min":0.01}]
    }});
    write(tmp.path(), "cell.json", &scene);
    write(tmp.path(), "request.json", &spec);
    tmp
}

#[test]
fn driven_lift_clears_the_whole_beam_and_preserves_a_subframe_stop() {
    let tmp = rig(0.22);
    let dir = tmp.path();
    let plan = solved(dir, "cell.json", "routed");
    let angle = keys(&plan, "swing");
    let time = crossing(&angle, 0.);
    let [x, y, z] = center(dir, time, "Beam");
    let motor = center(dir, time, "Motor");
    assert!((x - 0.5).abs() < 2e-5 && y.abs() < 2e-5);
    assert!((z + 2. * motor[2]).abs() < 2e-5);
    // Clear 40 mm of post, 10 mm of beam and a 10 mm gap.
    assert!((0.06 - 2e-5..=0.22 + 2e-5).contains(&z));

    // The other control's key pins the smooth sweep to its original angle.
    let expected = (-60f64 + 120. * 0.8 * 0.8 * (3. - 2. * 0.8)).to_radians();
    let [x, y, z] = center(dir, 0.8, "Beam");
    assert!((x - 0.5 * expected.cos()).abs() < 2e-5);
    assert!((y - 0.5 * expected.sin()).abs() < 2e-5);
    assert!(z.abs() < 2e-5);
}

#[test]
fn a_follower_limit_can_block_a_route_with_room_at_the_motor() {
    let tmp = rig(0.03);
    let dir = tmp.path();
    let mut spec = read(dir, "request.json");
    spec["iterations"] = json!(32);
    write(dir, "request.json", &spec);
    failures::rejected(dir, "exhausted");
}
