use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn panel() -> Session {
    let mut session = Session::default();
    let scene = include_str!("../examples/vision/panel.json");
    session.load(serde_json::from_str(scene).unwrap()).unwrap();
    session
}

fn context(s: &mut Session, args: Value) -> Value {
    run(s, "scene_context", args).unwrap()
}

#[test]
fn pages_are_deterministic_bounded_and_revision_guarded() {
    let mut s = panel();
    let mut seen = Vec::new();
    let mut offset = 0;
    loop {
        let report = context(
            &mut s,
            json!({"limit":100,"offset":offset,"maxBytes":1024,"ifRevision":1}),
        );
        assert_eq!(report["revision"], 1);
        assert_eq!(report["total"], 21);
        let rows = &report["parts"];
        let bytes = serde_json::to_vec(rows).unwrap().len();
        assert_eq!(report["partsBytes"], bytes);
        assert!(bytes <= 1024);
        for part in rows.as_array().unwrap() {
            seen.push(part["name"].as_str().unwrap().to_owned());
        }
        if report["truncated"] == false {
            assert!(report.get("nextOffset").is_none());
            break;
        }
        offset = report["nextOffset"].as_u64().unwrap();
        assert_eq!(offset, seen.len() as u64);
        assert!(offset > 0);
    }
    let mut names: Vec<_> = s.scene().parts.into_iter().map(|p| p.name).collect();
    names.sort();
    assert_eq!(seen, names);
    assert_eq!(context(&mut s, json!({"limit":2}))["nextOffset"], 2);
    assert_eq!(context(&mut s, json!({"offset":21}))["parts"], json!([]));
    let stale = run(&mut s, "scene_context", json!({"ifRevision":0})).unwrap_err();
    assert_eq!(stale.code, "revision_conflict");
}

#[test]
fn a_baseline_filters_and_explains_additions_removals_edits_and_reordering() {
    let baseline = json!({"version":1,"name":"Stock","unit":"mm","parts":[
        {"name":"rail","shape":{"type":"box","size":[25.4,25.4,25.4]}},
        {"name":"tab","shape":{"type":"box","size":[2,4,6]}},
        {"name":"cover","shape":{"type":"box","size":[2,4,6]}}
    ]});
    let mut current = baseline.clone();
    current["parts"][2]["shape"]["center"] = json!([25.4, 0, 0]);
    current["parts"][2]["color"] = json!("#abcdef");
    current["parts"][1]["name"] = json!("handle");
    current["parts"].as_array_mut().unwrap().reverse();
    let mut s = panel();
    let mut args = json!({"baseline":baseline,"scene":current,"unit":"in"});
    let report = context(&mut s, args.clone());
    assert_eq!(report["unit"], "in");
    assert_eq!(report["orderChanged"], true);
    assert_eq!(report["total"], 3);
    assert_eq!(
        report["counts"],
        json!({"added":1,"removed":1,"modified":1,"unchanged":1})
    );
    let rows = &report["parts"];
    assert_eq!(rows[0]["name"], "cover");
    assert_eq!(rows[0]["center"], json!([1.0, 0.0, 0.0]));
    assert_eq!(rows[0]["before"]["center"], json!([0.0, 0.0, 0.0]));
    assert_eq!(rows[0]["changedFields"], json!(["shape", "color"]));
    assert_eq!(rows[1]["change"], "added");
    assert_eq!(rows[2]["change"], "removed");
    assert!(rows[2].get("shape").is_none());
    assert_eq!(rows[2]["before"]["shape"], "box");
    args["parts"] = json!(["rail", "tab"]);
    args["changesOnly"] = json!(false);
    let scope = context(&mut s, args);
    assert_eq!(scope["total"], 2);
    assert_eq!(scope["parts"][0]["size"], json!([1.0, 1.0, 1.0]));
    assert_eq!(scope["orderChanged"], false);
    assert_eq!(s.revision, 1);
    assert_eq!(s.meshes().len(), 21);
}

#[test]
fn malformed_scopes_are_not_widened() {
    let mut s = panel();
    for bad in [
        json!({"changesOnly":true}),
        json!({"parts":[]}),
        json!({"parts":["cover","cover"]}),
        json!({"parts":["unknown"]}),
        json!({"unit":"kg"}),
        json!({"offset":22}),
        json!({"limit":0}),
        json!({"limit":101}),
        json!({"maxBytes":1023}),
        json!({"maxBytes":65537}),
        json!({"baseline":{"version":1,"name":"bad","parts":[{}]}}),
    ] {
        assert!(run(&mut s, "scene_context", bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(s.revision, 1);
}

#[test]
fn compact_review_keeps_evidence_and_selections_and_leaves_the_image_unchanged() {
    let mut s = panel();
    let mut args = json!({"frameWidthM":0.128,"target":[0,0,0],"point":[90,68],
        "region":[48,174,1,1],"requiredParts":["status","dial.knob"],"annotate":true});
    let mut full = run(&mut s, "visual_review", args.clone()).unwrap();
    args["compact"] = json!(true);
    let mut compact = run(&mut s, "visual_review", args).unwrap();
    let all = full["parts"].take();
    let kept = compact["parts"].take();
    assert_eq!(
        compact.as_object_mut().unwrap().remove("omittedParts"),
        Some(json!(16))
    );
    assert_eq!(compact, full);
    assert_eq!(compact["pass"], false);
    let kept = kept.as_array().unwrap();
    assert_eq!(kept.len(), 5);
    for name in ["cover", "status", "display.glass", "key.pause", "dial.knob"] {
        let row = all
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name)
            .unwrap();
        assert!(kept.contains(row), "{name}");
    }
    let args = json!({"images":false,"compact":true,"minEdgeContrast":255});
    let contrast = run(&mut s, "visual_review", args).unwrap();
    let pairs = contrast["contrast"]["weakPairs"].as_array().unwrap();
    assert!(!pairs.is_empty());
    for pair in pairs {
        for name in pair["parts"].as_array().unwrap() {
            assert!(contrast["parts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["name"] == *name));
        }
    }
}

#[test]
fn reference_findings_retain_affected_parts_even_without_a_selection() {
    let mut s = panel();
    let reference = run(&mut s, "visual_review", json!({"size":128})).unwrap();
    s.edit("key.mode", json!({"color":"#ff0000"})).unwrap();
    let report = run(
        &mut s,
        "visual_review",
        json!({
            "size":128,"compact":true,"images":false,
            "reference":{"colorTolerance":0,"imageBase64":reference["pngBase64"]}
        }),
    )
    .unwrap();
    assert_eq!(report["pass"], false);
    assert_eq!(
        report["comparison"]["regions"][0]["parts"][0]["name"],
        "key.mode"
    );
    assert!(report["parts"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["name"] == "key.mode"));
    assert_eq!(report["omittedParts"], 18);
    assert!(report.get("pngBase64").is_none());
}
