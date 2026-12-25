use super::{run, Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

const TOOL: &str = "scene_fit_linkage";

fn frame(plane: &str, [u, v, k]: [usize; 3]) -> Value {
    let pin = |name: &str, [x, y, z]: [i32; 3], center: [i32; 2], radius: i32, distance: i32| {
        let mut origin = [0; 3];
        (origin[u], origin[v], origin[k]) = (x, y, z);
        json!({"name":name,"shape":{"type":"profile_extrusion","plane":plane,
            "origin":origin,"distance":distance,"tolerance":0.005,
            "profile":{"type":"circle","center":center,"radius":radius}}})
    };
    // Reversed scene order. Centres (7,25) and (43,73) are 60 mm apart.
    // Common axial span [-4,5] mm. Highest tip at 8 mm.
    json!({"version":1,"unit":"mm","name":"Flapping toy","parts":[
        pin("Wing pin",[38,75,-7],[5,-2],4,12),
        pin("Wheel pin",[10,20,8],[-3,5],3,-12),
        {"name":"Frame","shape":{"type":"box","size":[20,20,20],"center":[-20,-20,-20]}}
    ]})
}

fn request() -> Value {
    json!({"parts":["Wheel pin","Wing pin"],"names":["Crank","Rocker","Rod","A","B"],
        "swingDeg":45,"rockerMm":30,"couplerMm":60,"widthMm":10,"thicknessMm":3,
        "studRadiusMm":2,"boreClearanceMm":0.2,"axialGapMm":0.5})
}

// Check actual animated GLB vertices, including between keys. Construct the
// expected moving pivots independently by intersecting the two pitch circles.
fn inspect(clip: &[u8], [u, v, k]: [usize; 3], t: f64, crank: f64) {
    let pose = feta::animation::pose(clip, t).unwrap();
    let meshes = feta::inspect::import::glb(&pose).unwrap().meshes;
    let (sin, cos) = (std::f64::consts::PI * t).sin_cos();
    let x = crank * cos;
    let y = crank * sin;
    let d = (x - 60.).hypot(y);
    let a = (d * d + 30. * 30. - 60. * 60.) / (2. * d);
    let b = (30. * 30. - a * a).sqrt();
    let transform = |x, y| [7. + 0.6 * x - 0.8 * y, 25. + 0.8 * x + 0.6 * y];
    let start = transform(x, y);
    let end = transform(
        60. + (a * (x - 60.) + b * y) / d,
        (a * y - b * (x - 60.)) / d,
    );
    for (name, center, radius, bottom, top) in [
        ("Wheel pin", [7., 25.], 3., -4., 8.),
        ("Wing pin", [43., 73.], 4., -7., 5.),
        ("Crank", [7., 25.], 3.21, -1., 2.),
        ("Rocker", [43., 73.], 4.21, -1., 2.),
        ("Crank", start, 2.21, -1., 2.),
        ("Rocker", end, 2.21, -1., 2.),
        ("Rod", start, 2.21, 8.5, 11.5),
        ("Rod", end, 2.21, 8.5, 11.5),
        ("A", start, 2., -1., 11.5),
        ("B", end, 2., -1., 11.5),
    ] {
        let mesh = meshes.iter().find(|m| m.name == name).unwrap();
        let (mut lo, mut hi, mut nearest) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY);
        for &index in &mesh.indices {
            let p = mesh.positions[index as usize].map(|x| f64::from(x) * 1000.);
            nearest = nearest.min((p[u] - center[0]).hypot(p[v] - center[1]));
            lo = lo.min(p[k]);
            hi = hi.max(p[k]);
        }
        assert!(
            (nearest - radius).abs() < 0.05,
            "{name} at {t}s: {nearest} vs {radius}"
        );
        assert!(
            (lo - bottom).abs() < 0.01 && (hi - top).abs() < 0.01,
            "{name} {lo}..{hi}"
        );
    }
}

fn replay(s: &mut Session, linkage: &Value, axes: [usize; 3], swing: f64, crank: f64) {
    assert!((linkage["groundMm"].as_f64().unwrap() - 60.).abs() < 1e-6);
    assert!((linkage["crankMm"].as_f64().unwrap() - crank).abs() < 0.001);
    assert!(linkage["maxClosureMm"].as_f64().unwrap() <= 0.05);
    let args = json!({"plan":linkage["motion"],"includeModel":true,"ifRevision":s.revision});
    let result = run(s, "simulate_motion", args).unwrap();
    assert_eq!(result["report"]["pass"], true);
    let spans = &result["report"]["attempts"][0]["joints"];
    for (i, expected) in [(0, 360.), (1, swing)] {
        assert!((spans[i]["span"].as_f64().unwrap() - expected).abs() < 0.05);
    }
    let clip = STANDARD
        .decode(result["dataBase64"].as_str().unwrap())
        .unwrap();
    for t in [0., 60.5 / 120., 1., 205.5 / 120., 2.] {
        inspect(&clip, axes, t, crank);
    }
}

#[test]
fn fitted_rigid_cycle_tracks_both_studs_on_every_sketch_plane() {
    for (plane, axes) in [("xy", [0, 1, 2]), ("yz", [1, 2, 0]), ("xz", [0, 2, 1])] {
        let mut s = Session::default();
        run(&mut s, "load", json!({"scene":frame(plane,axes)})).unwrap();
        let original = s.scene();
        let proposal = run(&mut s, TOOL, request()).unwrap();
        assert_eq!(s.revision, 1);
        assert_eq!(s.scene(), original);
        assert_eq!(proposal["bakedParts"], json!([]));
        run(&mut s, "load", json!({"scene":proposal["scene"]})).unwrap();
        replay(&mut s, &proposal["linkage"], axes, 45., 11.164182136);
        assert_eq!(s.revision, 2);
    }
}

#[test]
fn discover_and_refit_with_locks_in_one_guarded_revision() {
    let mut s = Session::default();
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    for key in request().as_object().unwrap().keys() {
        assert!(schema["tool"]["inputSchema"]["properties"]
            .get(key)
            .is_some());
    }
    let axes = [0, 2, 1];
    let mut args = request();
    args["scene"] = frame("xz", axes);
    let mut proposal = run(&mut s, TOOL, args).unwrap();
    proposal["scene"]["parts"][3]["color"] = json!("#AA9933");
    run(&mut s, "load", json!({"scene":proposal["scene"]})).unwrap();
    let approved = s.scene();
    assert!(run(&mut s, TOOL, request()).is_err());
    let mut change = request();
    change["swingDeg"] = json!(60);
    change["replace"] = json!(true);
    let mut recipe = json!({"lockParts":["Wheel pin","Wing pin","Frame","Crank"],
        "steps":[{"op":TOOL,"args":change}]});
    assert!(run(&mut s, "model_recipe", recipe.clone()).is_err());
    assert_eq!(s.scene(), approved);
    recipe["lockParts"].as_array_mut().unwrap().pop();
    let job = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":recipe}]});
    let result = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(result["committed"], true);
    assert_eq!(s.scene().parts[..3], approved.parts[..3]);
    assert_eq!(s.scene().parts[3].color, approved.parts[3].color);
    assert_eq!(s.scene().parts.len(), 8);
    assert!(run(&mut s, "transaction", job).is_err());
    replay(
        &mut s,
        &result["recipes"][0]["steps"][0]["linkage"],
        axes,
        60.,
        14.632500453,
    );
    run(&mut s, "undo", json!({"ifRevision":2})).unwrap();
    assert_eq!(s.scene(), approved);
}

#[test]
fn reject_invalid_pins_ownership_and_infeasible_sweeps_atomically() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":frame("xy",[0,1,2])})).unwrap();
    let original = s.scene();
    for (key, value) in [
        ("parts", json!(["Wheel pin", "Frame"])),
        ("parts", json!(["Wing pin", "Wing pin"])),
        ("names", json!(["Crank", "Rocker", "Rod", "A", "Rod"])),
        ("names", json!(["Crank", "Rocker", "Wing pin", "A", "B"])),
        ("replace", json!(true)),
        ("couplerMm", json!(90)),
        ("couplerMm", json!(31)),
        ("swingDeg", json!(180)),
        ("swingDeg", json!(1)),
        ("thicknessMm", json!(10)),
        ("widthMm", json!(8)),
        ("studRadiusMm", json!(5)),
        ("boreClearanceMm", json!(-0.01)),
        ("axialGapMm", json!(-1)),
    ] {
        let mut args = request();
        args[key] = value;
        assert!(run(&mut s, TOOL, args).is_err(), "{key}");
    }
    for (key, value) in [
        ("plane", json!("yz")),
        ("origin", json!([38, 75, 20])),
        ("origin", json!([2, 27, -7])),
        (
            "holes",
            json!([{"type":"circle","center":[5,-2],"radius":2}]),
        ),
    ] {
        let mut args = request();
        args["scene"] = frame("xy", [0, 1, 2]);
        args["scene"]["parts"][0]["shape"][key] = value;
        assert!(run(&mut s, TOOL, args).is_err(), "{key}");
    }
    assert_eq!(s.scene(), original);
    assert_eq!(s.revision, 1);
}
