use super::{blocked, close, scene, slab, touching};
use feta::{operations::run, session::Session};
use serde_json::json;

#[test]
fn penetration_thin_obstruction_and_trapped_slider_are_blocked() {
    let mut s = Session::default();
    let mut overlap = touching("lid");
    overlap["parts"][1]["shape"]["center"][1] = json!(0.011);
    let hit = run(
        &mut s,
        "exploded_view",
        json!({"scene":overlap,"anchor":"base"}),
    )
    .unwrap();
    blocked(&hit, "lid");
    // Both endpoints clear the foil. A continuous sweep must still reject the path.
    let foil = scene(vec![
        slab("foil", 0., 0.0173, 0.000025),
        slab("slider", 0., 0., 0.0001),
    ]);
    let args = json!({"scene":foil,"anchor":"foil","gapMm":80,"directions":{"slider":["+y"]}});
    blocked(&run(&mut s, "plan_disassembly", args).unwrap(), "slider");
    let trapped = scene(vec![
        slab("base", 0., -0.03, 0.01),
        slab("slider", 0., 0., 0.01),
        slab("stop", 0., 0.03, 0.01),
    ]);
    let mut args = json!({"scene":trapped,"anchor":"base","directions":{"slider":["-y","+y"],"stop":["+x"]},
        "before":[["slider","stop"]]});
    blocked(
        &run(&mut s, "exploded_view", args.clone()).unwrap(),
        "slider",
    );
    args["before"] = json!([["stop", "slider"]]);
    let released = run(&mut s, "plan_disassembly", args).unwrap();
    assert_eq!(released["pass"], true, "{released}");
    assert_eq!(released["steps"][1]["direction"], "+y");
}

#[test]
fn screw_can_pass_through_the_open_center_of_a_pattern() {
    // The pattern's bounding box overlaps the screw's path, its four posts do not.
    let posts = json!({"name":"base","shape":{"type":"radial_pattern","axis":[0,1,0],"count":4,
        "shape":{"type":"box","center":[0.04,0.04,0],"size":[0.01,0.01,0.01]}}});
    let source = scene(vec![posts, slab("screw", 0., 0., 0.01)]);
    let mut args = json!({"scene":source,"anchor":"base","directions":{"screw":["+y"]}});
    for infer in [true, false] {
        if !infer {
            args["fasteners"] = json!([]);
        }
        let plan = run(&mut Session::default(), "plan_disassembly", args.clone()).unwrap();
        assert_eq!(plan["pass"], true, "{plan}");
        assert_eq!(plan["steps"][0]["fastener"], infer);
    }
}

#[test]
fn parked_parts_leave_clearance_for_the_entire_next_sweep() {
    // The second block passes through (50,0,0) mm halfway to its target.
    // Staging the first there would clear both endpoints but hit it in transit.
    let model = scene(vec![
        slab("base", -0.05, 0., 0.02),
        slab("first", 0., 0., 0.02),
        slab("second", 0.05, -0.03, 0.02),
    ]);
    let args = json!({"scene":model,"gapMm":50,"anchor":"base",
        "directions":{"first":["+x"],"second":["+y"]},"before":[["first","second"]],"progress":0.75});
    let mut session = Session::default();
    let out = run(&mut session, "exploded_view", args).unwrap();
    assert_eq!(out["pass"], true);
    let x = out["scene"]["parts"][1]["shape"]["center"][0]
        .as_f64()
        .unwrap();
    let y = out["scene"]["parts"][2]["shape"]["center"][1]
        .as_f64()
        .unwrap();
    close(x, 0.12);
    close(y, -0.005);
    assert_eq!(out["steps"][1]["direction"], "+y");
    session
        .load(serde_json::from_value(out["scene"].clone()).unwrap())
        .unwrap();
    assert_eq!(
        run(&mut session, "detect_interference", json!({})).unwrap()["count"],
        0
    );
}

#[test]
fn stacked_parts_share_an_axis_but_keep_individual_gaps() {
    let stack = scene(vec![
        slab("base", 0., 0., 0.02),
        slab("frame", 0., 0.02, 0.02),
        slab("lid", 0., 0.04, 0.02),
    ]);
    let mut s = Session::default();
    let view = run(
        &mut s,
        "exploded_view",
        json!({"scene":stack,"gapMm":6,"preferredDirection":"+y"}),
    )
    .unwrap();
    assert_eq!(view["anchor"], "base");
    assert_eq!(view["steps"][0]["part"], "lid");
    close(view["steps"][0]["offset"][1].as_f64().unwrap(), 0.012);
    close(view["steps"][1]["offset"][1].as_f64().unwrap(), 0.006);
    let conflict = json!({"scene":stack,"before":[["lid","frame"],["frame","lid"]]});
    assert!(run(&mut s, "plan_disassembly", conflict).is_err());
}
