use super::{args, run, tray, Session, TOOL};
use serde_json::json;

#[test]
fn restoring_the_old_slot_must_not_bury_a_plug() {
    let mut s = Session::default();
    run(&mut s, "load", json!({"scene":tray()})).unwrap();
    let mut fitted = run(&mut s, TOOL, args()).unwrap()["scene"].take();
    let mut move_spine = args();
    move_spine["move"] = json!({"part":"Spine","byMm":32});
    run(&mut s, "load", json!({"scene":fitted})).unwrap();
    run(&mut s, TOOL, move_spine.clone()).unwrap();

    // The spine stops at Y=92 mm. A plug fits above it in the Near
    // slat's slot, clear of both the moved spine and its original bounds.
    fitted["parts"].as_array_mut().unwrap().push(json!({
        "name":"Plug","unit":"mm","shape":{"type":"box","size":[10,2,8],"center":[-26,94,36]}
    }));
    run(&mut s, "load", json!({"scene":fitted})).unwrap();
    let hits = run(&mut s, "detect_interference", json!({})).unwrap();
    assert_eq!(hits["count"], 0, "{hits}");
    let original = s.scene();
    let mut job = json!({"ifRevision":s.revision,"steps":[{"op":"model_recipe","args":{
        "lockParts":["Plug","Base"],"steps":[{"op":TOOL,"args":move_spine}]}}]});
    for distance in [32, -32] {
        job["steps"][0]["args"]["steps"][0]["args"]["move"]["byMm"] = json!(distance);
        assert!(run(&mut s, "transaction", job.clone()).is_err());
        assert_eq!(s.scene(), original);
    }
    // A 1 mm shift closes only the outer strip, leaving the plug clear.
    job["steps"][0]["args"]["steps"][0]["args"]["move"]["byMm"] = json!(-1);
    let done = run(&mut s, "transaction", job).unwrap();
    assert_eq!(done["committed"], true);
    let hits = run(&mut s, "detect_interference", json!({})).unwrap();
    assert_eq!(hits["count"], 0, "{hits}");
}
