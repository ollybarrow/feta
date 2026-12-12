use super::{fs, json, thread, Duration, Instant, Run};

#[test]
fn pause_during_authoring_waits_for_checkpoint_and_cancel_ends_session() {
    let mut run = Run::start("author", &[]);
    run.wait("author-1.json");
    run.submit(&["pause"], true);
    fs::write(run.tmp.path().join("continue"), "").unwrap();
    run.wait("out/rounds/base-1/agent.response");
    thread::sleep(Duration::from_millis(250));
    assert!(!run.tmp.path().join("out/rounds/base-1/model.glb").exists());
    run.submit(&["cancel"], true);
    assert!(!run.child.wait().unwrap().success());
    assert_eq!(run.read("out/status.json")["code"], "cancelled");
    assert_eq!(run.read("out/control.json")["closed"], true);
    assert!(!run.tmp.path().join("out/model.glb").exists());
}

#[test]
fn redirect_before_survey_freezes_only_the_latest_plan() {
    let mut run = Run::start("survey", &["--mode", "sketch"]);
    run.wait("surveyor-1.json");
    let queue = run.submit(&["redirect", "Green paint"], true);
    assert_eq!(queue["measurements_frozen"], false);
    run.verify(1, 1);
    assert_eq!(
        run.read("surveyor-2.json")["redirects"],
        json!(["Green paint"])
    );
    assert_eq!(run.read("out/control.json")["measurements_frozen"], true);
}

#[test]
fn stalled_external_renderer_obeys_the_same_deadline_without_charging_a_call() {
    let mut run = Run::start("renderer", &["--mode", "studio", "--max-seconds", "2"]);
    run.wait("rendering");
    let start = Instant::now();
    assert!(!run.child.wait().unwrap().success());
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!(run.read("out/status.json")["code"], "budget");
    assert_eq!(run.read("out/status.json")["calls"], 1);
    assert!(!run.tmp.path().join("out/model.glb").exists());
}
