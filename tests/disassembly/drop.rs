use super::{close, scene};
use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn fixture(height: f64, depth: f64) -> Session {
    // The top of the base is y=0. Its front edge is 150 mm ahead of
    // the lid centre. Neither part is centred at the origin along Z.
    let model = scene(vec![
        json!({"name":"base","shape":{"type":"box","center":[0,-0.0625,0.02],
            "size":[0.5,0.125,0.4]}}),
        json!({"name":"lid","shape":{"type":"box","center":[0,height/2.,0.07],
            "size":[0.45,height,depth]}}),
    ]);
    let mut s = Session::default();
    s.load(serde_json::from_value(model).unwrap()).unwrap();
    s
}

fn rules() -> Value {
    json!({"anchor":"base","directions":{"lid":["+y"]},
        "mount":{"part":"lid","heightMm":1000}})
}

#[test]
fn drop_is_an_optional_viewer_action_on_both_tools() {
    let mut s = fixture(0.24, 0.30);
    let rest = s.scene();
    let revision = s.revision;
    let mut args = rules();
    for name in ["plan_disassembly", "exploded_view"] {
        let hit = run(&mut s, "discover_tools", json!({"name":name})).unwrap();
        let field = &hit["tool"]["inputSchema"]["properties"]["mount"]["properties"]["drop"];
        assert_eq!(field["type"], "boolean");
        assert_eq!(field["default"], false);
    }
    let plain = run(&mut s, "exploded_view", args.clone()).unwrap();
    assert!(plain["mount"].get("drop").is_none());
    args["mount"]["drop"] = json!(false);
    assert_eq!(run(&mut s, "exploded_view", args.clone()).unwrap(), plain);
    args["mount"]["drop"] = json!("yes");
    assert!(run(&mut s, "plan_disassembly", args.clone()).is_err());
    args["mount"]["drop"] = json!(true);
    let plan = run(&mut s, "plan_disassembly", args.clone()).unwrap();
    let view = run(&mut s, "exploded_view", args).unwrap();
    assert!(plan["mount"]["drop"].is_object());
    assert_eq!(plan["mount"], view["mount"]);
    for key in ["steps", "scene", "motion"] {
        assert_eq!(view[key], plain[key]);
    }
    assert_eq!(s.scene(), rest);
    assert_eq!(s.revision, revision);
}

// Lowest Y of a rectangular cross-section rotated about the X axis.
fn bottom(y: f64, a: f64, height: f64, depth: f64) -> f64 {
    y - (height * a.cos().abs() + depth * a.sin().abs()) / 2.
}

#[test]
fn drop_clears_supports_through_rotation_and_lands_on_the_floor() {
    for (height, depth) in [(0.24, 0.30), (0.6, 0.12)] {
        let mut args = rules();
        args["mount"]["drop"] = json!(true);
        let plan = run(&mut fixture(height, depth), "plan_disassembly", args).unwrap();
        let mount = &plan["mount"];
        let drop = &mount["drop"];
        let value = |key: &str| drop[key].as_f64().unwrap();
        let radius = height.hypot(depth) / 2.;
        close(value("radiusM"), radius);
        let clearance = value("outM") - 0.15 - radius;
        assert!(clearance > 0.);
        close(value("clearanceMm") / 1000., clearance);
        if height > depth {
            // A straight withdrawal would let a corner hit the fixed base.
            let reach = mount["offsetsM"][0][2].as_f64().unwrap();
            assert!(reach < 0.15 + radius && reach < value("outM"));
        }
        let keys: Vec<[f64; 3]> = serde_json::from_value(drop["landingKeys"].clone()).unwrap();
        assert!(keys.len() >= 2);
        let [impact, y, a] = keys[0];
        close(value("impactS"), impact);
        close(value("gravityMps2"), 9.81);
        let spin = value("spinRadS");
        assert!(impact > 0. && spin > 0.);
        // The 500 mm wide base sets the approach gap to 50 mm.
        // Start with the lid centre at 1 m plus that lift, at zero speed.
        let flight = |t: f64| 1.05 - 9.81 * t * t / 2.;
        close(a, spin * impact);
        close(y, flight(impact));
        for i in 0..1000 {
            let t = impact * f64::from(i) / 1000.;
            assert!(bottom(flight(t), spin * t, height, depth) > 0.);
        }
        close(bottom(y, a, height, depth), 0.);
        assert!(keys.windows(2).all(|k| k[0][0] < k[1][0]));
        for &[_, y, a] in &keys {
            assert!(bottom(y, a, height, depth) >= -1e-6);
        }
        let [_, y, a] = *keys.last().unwrap();
        close(bottom(y, a, height, depth), 0.);
    }
}
