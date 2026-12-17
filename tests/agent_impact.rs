use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn plan(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn stand() -> Session {
    let mut s = Session::default();
    s.load(serde_json::from_str(include_str!("../examples/assembly/source.json")).unwrap())
        .unwrap();
    s
}

#[test]
fn changes_follow_directed_mates_and_rigid_groups_and_preserve_revision() {
    let mut s = stand();
    let args = json!({"parts":["base"],"ifRevision":1,
        "plans":{"assembly":plan(include_str!("../examples/assembly/mates.json"))},
        "intents":[{"id":"reach","parts":["arm"],"why":"Keep the contact point in reach"}],
        "artifacts":[{"name":"arm.step","parts":["arm"]},{"name":"stand.glb"}]});
    let report = run(&mut s, "change_impact", args.clone()).unwrap();
    assert_eq!(
        report["affectedParts"],
        json!(["arm", "base", "collar", "post", "top"])
    );
    assert_eq!(report["affectedGroups"], json!(["slider"]));
    assert_eq!(report["affectedIntents"], json!(["reach"]));
    assert_eq!(report["staleArtifacts"], json!(["arm.step", "stand.glb"]));
    assert_eq!(report["cycles"], json!([]));
    let arm = report["reasons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["item"] == "part:arm")
        .unwrap();
    assert_eq!(arm["from"], "part:post");
    assert_eq!(arm["depth"], 2);

    let mut reverse = args;
    reverse["parts"] = json!(["top"]);
    let report = run(&mut s, "change_impact", reverse).unwrap();
    assert_eq!(report["affectedParts"], json!(["top"]));
    assert_eq!(report["affectedIntents"], json!([]));
    assert_eq!(report["staleArtifacts"], json!(["stand.glb"]));
    assert_eq!(report["affectedMates"], json!(["0"]));
    assert_eq!(s.revision, 1);
}

#[test]
fn beacon_routes_and_dimensions_depend_on_mounted_board() {
    let mut s = Session::default();
    let assembly = plan(include_str!("../examples/electronics/assembly.json"));
    let mut parts = assembly["groups"]["Board assembly"]
        .as_array()
        .unwrap()
        .clone();
    parts.extend([json!("Base"), json!("Standoff A")]);
    let boxes: Vec<_> = parts
        .iter()
        .map(|name| json!({"name":name,"shape":{"type":"box","size":[0.1,0.1,0.1]}}))
        .collect();
    let report = run(&mut s,"change_impact",json!({
        "scene":{"version":1,"name":"Beacon","parts":boxes},
        "parts":["Base"],"plans":{"assembly":assembly,
            "wiring":plan(include_str!("../examples/electronics/wiring.json")),
            "tolerance":plan(include_str!("../examples/electronics/tolerance.json"))},
        "artifacts":[{"name":"cut.csv","wires":["Positive"]},{"name":"spacer.step","parts":["Standoff A"]}]
    })).unwrap();
    assert_eq!(report["affectedConnectors"], json!(["J1"]));
    assert_eq!(report["affectedWires"], json!(["Positive", "Return"]));
    assert_eq!(report["affectedDimensions"], json!(["board thickness"]));
    assert_eq!(report["affectedStacks"], json!(["Height above plate"]));
    assert_eq!(report["staleArtifacts"], json!(["cut.csv"]));
    assert_eq!(report["missingReferences"], json!([]));
    assert_eq!(
        report["recheck"],
        json!([
            "inspect_geometry",
            "detect_interference",
            "wiring",
            "assembly",
            "validate_tolerances"
        ])
    );
    assert_eq!(s.revision, 0);
}

#[test]
fn explicit_links_and_constraints_handle_cycles_missing_refs_and_unrelated_labels() {
    let mut s = stand();
    let report = run(&mut s,"change_impact",json!({
        "parts":["removed"],
        "plans":{"parametric":{"constraints":[{"type":"align","axis":"x","reference":"base","target":"post"}]}},
        "links":[{"from":"removed","to":"base","reason":"collar"},{"from":"post","to":"base"}],
        "artifacts":[{"name":"top","parts":["arm"]},{"name":"plate","parts":["base"]},{"name":"wires.csv","wires":["signal"]}]
    })).unwrap();
    assert_eq!(report["affectedParts"], json!(["base", "post", "removed"]));
    assert_eq!(report["affectedConstraints"], json!(["0"]));
    assert_eq!(report["missingParts"], json!(["removed"]));
    assert_eq!(
        report["missingReferences"],
        json!(["part:removed", "wire:signal"])
    );
    assert_eq!(report["staleArtifacts"], json!(["plate"]));
    assert_eq!(report["cycleCount"], 1);
    assert_eq!(report["truncated"], false);
}

#[test]
fn long_chains_keep_all_affected_names_and_report_truncation() {
    let mut s = Session::default();
    let links = (0..512)
        .map(|i| json!({"from":format!("p{i}"),"to":format!("p{}",i+1)}))
        .collect::<Vec<_>>();
    let result = run(
        &mut s,
        "change_impact",
        json!({"parts":["p0"],"links":links}),
    )
    .unwrap();
    assert_eq!(result["affectedParts"].as_array().unwrap().len(), 513);
    assert_eq!(result["reasonCount"], 512);
    assert_eq!(result["reasons"].as_array().unwrap().len(), 128);
    assert_eq!(result["truncated"], true);
}

#[test]
fn invalid_references_and_unsupported_plan_keys_are_rejected() {
    let mut s = stand();
    for args in [
        json!({"parts":[]}),
        json!({"parts":["top","top"]}),
        json!({"parts":["top"],"plans":{"assembly":{"mates":[{"target":"post"}]}}}),
        json!({"parts":["top"],"plans":{"other":{}}}),
        json!({"parts":["top"],"links":[{"from":"base","to":""}]}),
        json!({"parts":["top"],"artifacts":[{"name":"a","parts":[]}]}),
        json!({"parts":["top"],"artifacts":[{"name":"a"},{"name":"a"}]}),
        json!({"parts":["top"],"ifRevision":0}),
    ] {
        assert!(
            run(&mut s, "change_impact", args.clone()).is_err(),
            "{args}"
        );
    }
    assert_eq!(s.revision, 1);
}

#[test]
fn transaction_uses_candidate_roots_and_whole_scene_occlusion() {
    let mut s = stand();
    let report = run(
        &mut s,
        "transaction",
        json!({
            "dryRun":true,
            "steps":[{"op":"edit","args":{"name":"base","changes":{"color":"#112233"}}}],
            "intents":[{"id":"visibility","parts":["top"],"why":"Keep top visible",
                "tool":"visual_review","args":{"requiredParts":["top"],"size":64}}],
            "impact":{"links":[{"from":"base","to":"post"}],
                "artifacts":[{"name":"post.step","parts":["post"]}]}
        }),
    )
    .unwrap();
    assert_eq!(report["impact"]["changedParts"], json!(["base"]));
    assert_eq!(report["impact"]["affectedIntents"], json!(["visibility"]));
    assert_eq!(report["impact"]["staleArtifacts"], json!(["post.step"]));
    assert_eq!(s.revision, 1);
}
