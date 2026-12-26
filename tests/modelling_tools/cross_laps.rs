#[path = "cross_laps/plug.rs"]
mod plug;

use super::{part, run, Session};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

const TOOL: &str = "scene_fit_cross_laps";

fn tray() -> Value {
    // Notches meet halfway up the shared 12..92 mm interval, at Y = 52.
    json!({"name":"Tray","version":1,"unit":"mm","parts":[
        {"name":"Near","color":"#D62D11","shape":{"type":"box","size":[220,96,10],"center":[0,48,36]}},
        {"name":"Far","shape":{"type":"box","size":[220,96,10],"center":[0,48,-43]}},
        {"name":"Spine","shape":{"type":"box","size":[14,80,200],"center":[-26,52,0]}},
        {"name":"Base","shape":{"type":"box","size":[240,6,220],"center":[0,-4,0]}}
    ]})
}

fn args() -> Value {
    json!({"parts":["Near","Far"],"fromParts":["Spine"],"clearanceMm":0.2,"minWebMm":8})
}

fn shifted(mm: i32) -> Value {
    let mut a = args();
    a["move"] = json!({"part":"Near","byMm":mm});
    a
}

fn check_glb(s: &Session, near: f64) {
    let data = STANDARD.encode(feta::glb::packed(&s.meshes()).unwrap());
    let mut empty = Session::default();
    for name in ["Near", "Far"] {
        let request = json!({"a":name,"b":"Spine","glbBase64":data});
        let gap = run(&mut empty, "measure_between", request).unwrap();
        assert!((0.2..=0.25).contains(&(gap["distance"].as_f64().unwrap() * 1000.)));
    }
    // Probe both slot floors and cheeks. Opposite mouths must stay open.
    for (name, points, mouth) in [
        (
            "Near",
            json!([[-26, 51.9, near], [-33.2, 70, near], [-18.8, 87, near]]),
            [-26., 96., near],
        ),
        (
            "Spine",
            json!([
                [-26, 52.1, near],
                [-26, 35, near - 5.2],
                [-26, 23, near + 5.2],
                [-26, 52.1, -43],
                [-26, 30, -48.2],
                [-26, 26, -37.8]
            ]),
            [-26., 12., near],
        ),
    ] {
        let mut q =
            json!({"name":name,"glbBase64":data,"unit":"mm","points":points,"tolerance":0.01});
        let hits = run(&mut empty, "measure_surface_error", q.clone()).unwrap();
        assert_eq!(hits["pass"], true, "{hits}");
        q["points"] = json!([mouth]);
        let miss = run(&mut empty, "measure_surface_error", q).unwrap();
        assert_eq!(miss["delivered"]["outsideTolerance"], 1);
    }
}

#[test]
fn discover_both_faces_and_recut_only_the_moved_slats_joint() {
    let mut s = Session::default();
    let hits = run(
        &mut s,
        "discover_tools",
        json!({"query":"cross lap","limit":1}),
    )
    .unwrap();
    assert_eq!(hits["ranked"][0], TOOL);
    let schema = run(&mut s, "discover_tools", json!({"name":TOOL})).unwrap();
    for field in shifted(1).as_object().unwrap().keys() {
        assert!(schema["tool"]["inputSchema"]["properties"]
            .get(field)
            .is_some());
    }
    run(&mut s, "load", json!({"scene":tray()})).unwrap();
    let proposal = run(&mut s, TOOL, args()).unwrap();
    assert_eq!(proposal["bakedParts"], json!([]));
    assert_eq!(part(&proposal, "Near")["color"], "#D62D11");
    // Preserve the stock gauge for single-thickness DXF layouts.
    assert_eq!(part(&proposal, "Near")["shape"]["distance"], 0.01);
    assert_eq!(part(&proposal, "Spine")["shape"]["distance"], 0.014);
    for name in ["Spine", "Near", "Far"] {
        assert_eq!(part(&proposal, name)["shape"]["type"], "profile_extrusion");
    }
    let cuts = proposal["crossLaps"].as_array().unwrap();
    assert_eq!(cuts.len(), 4);
    for cut in cuts {
        let spine = cut["part"] == "Spine";
        let (face, width, depth) = if spine {
            ("-y", 10.4, 40.1)
        } else {
            ("+y", 14.4, 44.1)
        };
        assert_eq!(cut["face"], face);
        assert!((cut["widthMm"].as_f64().unwrap() - width).abs() < 0.01);
        assert!((cut["depthMm"].as_f64().unwrap() - depth).abs() < 0.01);
        for field in ["nativeGapMm", "packedGapMm"] {
            assert!((0.2..=0.25).contains(&cut[field].as_f64().unwrap()));
        }
    }
    // Use the returned scene in a fresh session, without the box seed.
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":proposal["scene"]})).unwrap();
    let before = s.scene();
    check_glb(&s, 36.);
    let mut job = json!({"ifRevision":1,"steps":[{"op":"model_recipe","args":{
        "lockParts":["Spine"],"steps":[{"op":TOOL,"args":shifted(-16)}]}}]});
    assert!(run(&mut s, "transaction", job.clone()).is_err());
    job["steps"][0]["args"]["lockParts"] = json!(["Far", "Base"]);
    job["dryRun"] = json!(true);
    let preview = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(preview["committed"], false);
    assert_eq!(s.scene(), before);
    job["dryRun"] = json!(false);
    let done = run(&mut s, "transaction", job.clone()).unwrap();
    assert_eq!(done["recipes"], preview["recipes"]);
    assert_eq!(done["changedParts"], json!(["Near", "Spine"]));
    assert_eq!(
        done["recipes"][0]["steps"][0]["crossLaps"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    for i in [1, 3] {
        assert_eq!(before.parts[i], s.scene().parts[i]);
    }
    check_glb(&s, 20.);
    assert_eq!(
        run(&mut s, "transaction", job).unwrap_err().code,
        "revision_conflict"
    );
    run(&mut s, "undo", json!({"ifRevision":2})).unwrap();
    assert_eq!(s.scene(), before);
}

#[test]
fn require_complete_crossings_and_enough_material_for_every_joint() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":tray()})).unwrap();
    let before = s.scene();
    for (key, value) in [
        ("parts", json!(["Near", "Spine"])),
        ("fromParts", json!(["Far"])),
        ("fromParts", json!(["Spine", "Spine"])),
        ("clearanceMm", json!(-0.1)),
        ("minWebMm", json!(41)),
    ] {
        let mut a = args();
        a[key] = value;
        assert!(run(&mut s, TOOL, a).is_err(), "{key}");
    }
    for (key, value) in [
        ("size", [10, 10, 200]),  // no unique normal
        ("size", [200, 80, 10]),  // parallel to both slats
        ("center", [0, 140, 0]),  // no overlap in height
        ("center", [99, 52, 0]),  // insufficient cheek stock
        ("center", [110, 52, 0]), // tenon stops inside slats
        ("center", [0, 52, 57]),  // crosses only one slat
    ] {
        let mut a = args();
        a["scene"] = tray();
        a["scene"]["parts"][2]["shape"][key] = json!(value);
        assert!(run(&mut s, TOOL, a).is_err(), "{key} {value:?}");
    }
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn refuse_to_erase_a_custom_cut_or_leave_a_stale_mate() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":tray()})).unwrap();
    let mut scene = run(&mut s, TOOL, args()).unwrap()["scene"].take();
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    let before = s.scene();
    let mut incomplete = shifted(-16);
    incomplete["parts"] = json!(["Near"]);
    assert!(run(&mut s, TOOL, incomplete).is_err());
    assert!(run(&mut s, TOOL, shifted(-63)).is_err()); // too little web between slots
    assert_eq!(s.scene(), before);
    scene["parts"][0]["shape"]["holes"] =
        json!([{"type":"circle","center":[0.04,0.03],"radius":0.004}]);
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    let custom = s.scene();
    assert!(run(&mut s, TOOL, shifted(-16)).is_err());
    assert_eq!(s.scene(), custom);
}
