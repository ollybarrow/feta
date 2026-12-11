use super::Run;
use serde_json::{json, Value};
use std::{fs, path::Path};

pub(super) fn plan(mode: &str, attempt: usize) -> Value {
    if mode == "measure-contacts" {
        return json!({"frame":"Y up", "checks":[
          {"label":"Feet","parts":"body","metric":"min","axis":"y","target":[0],"tolerance":0.001,"basis":"floor"},
          {"label":"Width","parts":"body","metric":"span","axis":"x","target":3,"tolerance":0.01,"basis":"brief"}
        ]});
    }
    if mode == "measure-invalid" || (mode == "measure-retry" && attempt == 1) {
        return json!({"frame": "metres +Y up", "checks": "invalid"});
    }
    let (axis, target) = match mode {
        "measure" => ("x", 3),
        "measure-exhaust" => ("x", 8),
        "measure-regression" => ("x", 2),
        _ => ("y", 1),
    };
    json!({"frame":"metres +Y up","checks":[{
        "label":"Body extent","parts":"body","metric":"span","axis":axis,
        "target":target,"tolerance":0.01,"basis":"brief"
    }]})
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn audit(run: &Run, round: &str, pass: bool) -> Value {
    let report = read(&run.dir().join(format!("rounds/{round}/audit.json")));
    assert_eq!(report["pass"], pass, "{report}");
    assert_eq!(report["results"].as_array().unwrap().len(), 1);
    assert_eq!(report["issues"].as_array().unwrap().is_empty(), pass);
    report["issues"].clone()
}

#[test]
fn frozen_dimensions_route_each_failed_glb_to_the_next_artist_before_visual_approval() {
    let r = super::run("measure");
    assert!(r.output.status.success(), "{}", r.error());
    assert_eq!(
        r.roles(),
        ["surveyor", "author", "finisher", "repair", "reviewer"]
    );
    let expected = read(&r.dir().join("measurements.json"));
    assert_eq!(expected["checks"][0]["target"].as_f64(), Some(3.));
    let survey = &r.events[0];
    assert_eq!(survey["images"].as_array().unwrap().len(), 2);
    assert_eq!(survey["images"], r.events[1]["images"]);
    for event in &r.events[1..] {
        assert_eq!(event["measurements"], expected, "{}", event["role"]);
    }

    let base = audit(&r, "base-1", false);
    let finished = audit(&r, "01", false);
    assert_ne!(base, finished, "feedback must reflect the new measurement");
    assert_eq!(r.events[2]["issues"], base);
    assert_eq!(r.events[3]["issues"], finished);
    audit(&r, "02", true);
    assert_eq!(r.status()["round"], 2);
    assert_eq!(
        fs::read(r.dir().join("model.glb")).unwrap(),
        fs::read(r.dir().join("rounds/02/model.glb")).unwrap()
    );
}

#[test]
fn repeated_dimension_failures_cannot_publish_even_with_a_permissive_reviewer() {
    let r = super::run("measure-exhaust");
    assert!(!r.output.status.success());
    assert_eq!(r.status()["status"], "unapproved", "{}", r.error());
    assert!(!r.roles().contains(&"reviewer"));
    for round in ["base-1", "01", "02", "03", "04"] {
        audit(&r, round, false);
    }
    for name in ["model.glb", "preview.png"] {
        assert!(!r.dir().join(name).exists());
    }
}

#[test]
fn a_dimensional_regression_during_repair_keeps_the_visual_blocker_open() {
    let r = super::run("measure-regression");
    assert!(r.output.status.success(), "{}", r.error());
    assert_eq!(
        r.roles(),
        ["surveyor", "author", "finisher", "reviewer", "repair", "repair", "reviewer"]
    );
    audit(&r, "01", true);
    let defect = audit(&r, "02", false);
    let pending = r.events[5]["issues"].as_array().unwrap();
    assert!(pending.contains(&defect[0]));
    assert!(pending.contains(&json!("The handle protrudes through the shell.")));
    audit(&r, "03", true);
}

#[test]
fn retry_invalid_survey_once_before_allowing_the_modeler_to_start() {
    let r = super::run("measure-retry");
    assert!(r.output.status.success(), "{}", r.error());
    assert_eq!(
        r.roles(),
        ["surveyor", "surveyor", "author", "finisher", "reviewer"]
    );
    assert_eq!(r.events[0]["images"], r.events[1]["images"]);
    assert!(!r.events[1]["issues"].as_array().unwrap().is_empty());
    let invalid = super::run("measure-invalid");
    assert_eq!(invalid.roles(), ["surveyor", "surveyor"]);
    assert!(!invalid.output.status.success());
    assert!(!invalid.dir().join("model.glb").exists());
}

#[test]
fn support_sheet_reaches_the_artist_repair_and_reviewer_for_each_new_export() {
    let run = super::run("measure-contacts");
    assert!(run.output.status.success(), "{}", run.error());
    for (role, round) in [("finisher", "base-1"), ("repair", "01"), ("reviewer", "02")] {
        let event = run.events.iter().find(|e| e["role"] == role).unwrap();
        let sheet = run
            .dir()
            .join("rounds")
            .join(round)
            .join("views/supports.png");
        assert!(event["images"]
            .as_array()
            .unwrap()
            .contains(&json!(sheet.canonicalize().unwrap())));
        let decoder = png::Decoder::new(fs::File::open(sheet).unwrap())
            .read_info()
            .unwrap();
        assert_eq!(decoder.info().width, 1600);
    }
}

pub(super) fn check_permissions(mode: &str, role: &str, args: &[String], task: &Value) {
    let enabled = mode == "measure" && role == "surveyor";
    assert_eq!(task["research"], enabled);
    let flag = if enabled {
        r#"web_search="live""#
    } else {
        r#"web_search="disabled""#
    };
    assert!(args.iter().any(|a| a == flag));
}
