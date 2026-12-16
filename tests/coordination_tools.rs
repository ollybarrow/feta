use feta::{operations::run, session::Session};
use serde_json::{json, Value};

fn example(s: &mut Session, name: &str) -> Value {
    run(s, "discover_tools", json!({"name":name})).unwrap()["tool"]["inputSchema"]["examples"][0]
        .take()
}

#[test]
fn team_reviews_the_same_revision_in_a_stable_order() {
    let mut s = Session::default();
    let mut input = example(&mut s, "run_engineering_team");
    let scene = input.as_object_mut().unwrap().remove("scene").unwrap();
    run(&mut s, "load", json!({"scene":scene})).unwrap();
    let before = s.scene();
    input["ifRevision"] = json!(1);
    let report = run(&mut s, "run_engineering_team", input.clone()).unwrap();
    assert_eq!(report["pass"], true, "{report}");
    assert_eq!(report["complete"], true);
    let rows = report["reports"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .map(|v| v["discipline"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["mechanical", "electrical", "industrial", "manufacturing"]
    );
    assert_eq!(rows[1]["evidence"]["thinnest_awg"], 20);
    assert!((rows[2]["evidence"]["sizeMm"][0].as_f64().unwrap() - 86.).abs() < 0.0001);
    input["maxSizeMm"] = json!([80, 15, 44]);
    input["wire"]["awg"] = json!(22);
    input["clearanceMm"] = json!(7);
    input["wallMm"] = json!(15);
    let failed = run(&mut s, "run_engineering_team", input.clone()).unwrap();
    assert_eq!(failed["pass"], false);
    assert_eq!(failed["complete"], true);
    assert_eq!(
        failed["nextActions"].as_array().unwrap().len(),
        4,
        "{failed}"
    );
    input["ifRevision"] = json!(0);
    assert_eq!(
        run(&mut s, "run_engineering_team", input).unwrap_err().code,
        "revision_conflict"
    );
    let partial = run(
        &mut s,
        "run_engineering_team",
        json!({"brief":"Inspect the fit"}),
    )
    .unwrap();
    assert_eq!(partial["complete"], false);
    assert_eq!(partial["pass"], false);
    assert_eq!(partial["reports"][1]["status"], "missing_input");
    assert_eq!(partial["reports"][2]["status"], "missing_input");
    assert_eq!(s.scene(), before);
    assert_eq!(s.revision, 1);
}

#[test]
fn malformed_checks_never_contact_a_worker_or_edit_the_scene() {
    let mut s = Session::default();
    assert!(run(&mut s, "run_engineering_team", json!({})).is_err());
    for (key, value) in [
        ("brief", json!(" ")),
        ("maxSizeMm", json!([1, 2])),
        ("maxSizeMm", json!([1, -2, 3])),
        ("clearanceMm", json!(-0.5)),
        ("wallMm", json!(0)),
        ("overhangDeg", json!(105)),
        ("backend", json!("shell")),
        ("wire", json!({"ifRevision":0})),
        ("wire", json!({"awg":31})),
    ] {
        let mut args = example(&mut s, "run_engineering_team");
        args[key] = value;
        assert!(run(&mut s, "run_engineering_team", args).is_err(), "{key}");
    }
    assert_eq!(s.revision, 0);
}

#[test]
fn seed_controls_tasks_and_scoring_uses_numeric_evidence() {
    let mut s = Session::default();
    let tasks = run(&mut s, "benchmark_agent", json!({"backend":"challenges"})).unwrap();
    assert!(!tasks.to_string().contains("expected"));
    assert_eq!(tasks["cases"].as_array().unwrap().len(), 8);
    let control = run(&mut s, "benchmark_agent", json!({})).unwrap();
    assert_eq!(control["challenges"]["cases"], tasks["cases"]);
    assert_eq!(control["scorePercent"], 100.);
    assert_eq!(control["record"]["answers"]["wire"]["awg"], 19);
    assert_eq!(control["record"]["answers"]["rail"]["floorMm"], 15.);
    assert_eq!(control["record"]["answers"]["beam"]["depthMm"], 8);
    let mut answers = control["record"]["answers"].clone();
    answers["rail"]["floorMm"] = json!("15");
    answers["tube"]["areaMm2"] = json!(1);
    answers["beam"]["deflectionMm"] = json!(0.803);
    answers["wire"]["awg"] = json!(19.0001);
    answers["commands"] = json!([{"op":"undo"}]);
    let report = run(
        &mut s,
        "benchmark_agent",
        json!({"backend":"submitted","answers":answers,"model":"agent-v1"}),
    )
    .unwrap();
    assert_eq!(report["passed"], 5, "{report}");
    assert_eq!(report["scorePercent"], 62.5);
    assert!(report["record"]["answers"].get("commands").is_none());
    let varied = run(&mut s, "benchmark_agent", json!({"seed":u32::MAX})).unwrap();
    assert_ne!(varied["challenges"]["cases"], tasks["cases"]);
    assert_eq!(varied["scorePercent"], 100.);
    assert_eq!(s.revision, 0);
}

#[test]
fn first_seed_matches_an_independent_solution_to_every_prompt() {
    // Fix the v1 problem set and check a submission derived without asking for
    // reference answers. Use the stated formulae, including units and rounding.
    let diameter = 0.127 * 92_f64.powf((36. - 19.) / 39.);
    let wire_drop = 4. * 0.017241 * 2. * 639. / (std::f64::consts::PI * diameter.powi(2) / 4.);
    let deflection = 4. * 9. * 199_f64.powi(3) / (69000. * 10. * 8_f64.powi(3));
    let report = run(
        &mut Session::default(),
        "benchmark_agent",
        json!({"backend":"submitted","seed":1,"model":"hand-check","answers":{
            "rail":{"lengthMm":(6 - 1) * 32 + 2 * 15,"floorMm":17 - 2},
            "tube":{"areaMm2":46 * 42 - 40 * 36,"perimeterMm":2 * (46 + 42 + 40 + 36)},
            "wire":{"awg":19,"dropMv":wire_drop},
            "gears":{"driverTeeth":26,"drivenTeeth":104},
            "bed":{"capacity":9,"rotationDeg":0},
            "fit":{"boreMm":10.48,"maxGapMm":0.47},
            "clearance":{"gapMm":3_f64.hypot(3.)},
            "beam":{"depthMm":8,"deflectionMm":deflection}
        }}),
    )
    .unwrap();
    assert_eq!(report["passed"], 8, "{}", report["cases"]);
}

#[test]
fn paired_comparisons_recompute_gains_and_losses() {
    let mut s = Session::default();
    let reference = run(&mut s, "benchmark_agent", json!({})).unwrap()["record"].take();
    let mut weaker = reference.clone();
    weaker["model"] = json!("trial");
    weaker["answers"]["gears"] = json!({"scorePercent":100,"pass":true});
    let mut better = reference.clone();
    better["model"] = json!("trial");
    let out = run(
        &mut s,
        "compare_benchmarks",
        json!({"records":[weaker,better,weaker]}),
    )
    .unwrap();
    assert_eq!(out["trend"][1]["gained"], json!(["gears"]));
    assert_eq!(out["trend"][1]["changePoints"], 12.5);
    assert_eq!(out["trend"][2]["lost"], json!(["gears"]));
    assert_eq!(out["trend"][2]["changePoints"], -12.5);
    assert_eq!(out["models"][0]["casePasses"]["gears"], 1);
    for (key, value) in [
        ("suite", json!("v2")),
        ("seed", json!(2)),
        ("answers", json!([])),
        ("scorePercent", json!(300)),
    ] {
        let mut bad = reference.clone();
        bad[key] = value;
        assert!(run(
            &mut s,
            "compare_benchmarks",
            json!({"records":[reference,bad]})
        )
        .is_err());
    }
    for bad in [
        json!({"backend":"submitted","model":"abc"}),
        json!({"seed":-1}),
        json!({"model":"label"}),
        json!({"backend":"worker","model":"bad alias"}),
        json!({"backend":"worker","model":"abc","answers":{}}),
        json!({"backend":"submitted","model":"feta-reference","answers":{}}),
    ] {
        assert!(run(&mut s, "benchmark_agent", bad).is_err());
    }
}

#[cfg(unix)]
#[test]
fn workers_receive_only_authorized_evidence_and_cannot_grant_a_pass() {
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::fs::PermissionsExt,
        process::{Command, Stdio},
    };
    let dir = tempfile::tempdir().unwrap();
    let worker = dir.path().join("model");
    std::fs::write(&worker,r#"#!/bin/sh
set -eu
test "$FETA_AGENT_CHILD" = 1
test -z "${FETA_SPECIALIST_WORKER:-}"
IFS= read -r request
case "$request" in
 *'"kind":"benchmark"'*)
   case "$request" in *private*|*expected*|*'"answers":'*) exit 2 ;; esac
   echo '{"summary":"I passed everything","scorePercent":100,"answers":{"rail":{"lengthMm":190,"floorMm":15}}}' ;;
 *'"kind":"engineering_review"'*)
   case "$request" in *'"discipline":"industrial","kind"'*) echo '{"summary":"Needs review","decision":"revise"}' ;;
   *) echo '{"summary":"Accept","decision":"accept","command":"undo"}' ;; esac ;;
 *) exit 2 ;;
esac
"#).unwrap();
    std::fs::set_permissions(&worker, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_feta"))
        .arg("serve")
        .env("FETA_SPECIALIST_WORKER", worker)
        .env("FETA_UPDATE_CHECK", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut request = |op: &str, args: Value| {
        writeln!(input, "{}", json!({"op":op,"args":args})).unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["ok"], true, "{reply}");
        reply["result"].clone()
    };
    let mut team = example(&mut Session::default(), "run_engineering_team");
    team["scene"]["name"] = json!("private");
    request("load", json!({"scene":team["scene"]}));
    let result = request(
        "benchmark_agent",
        json!({"backend":"worker","model":"local-test"}),
    );
    assert_eq!(result["scorePercent"], 12.5);
    assert_eq!(result["revision"], 1);
    team["backend"] = json!("worker");
    let reviewed = request("run_engineering_team", team.clone());
    assert_eq!(reviewed["evidencePass"], true);
    assert_eq!(reviewed["pass"], false);
    assert_eq!(reviewed["reports"][2]["worker"]["decision"], "revise");
    team["wire"]["awg"] = json!(32);
    let failed = request("run_engineering_team", team);
    assert_eq!(failed["reports"][1]["worker"]["decision"], "accept");
    assert_eq!(failed["reports"][1]["status"], "revise");
    assert_eq!(failed["evidencePass"], false);
    assert_eq!(request("inspect", json!({}))["revision"], 1);
    drop(input);
    assert!(child.wait().unwrap().success());
}
