use super::*;
use serde_json::{json, Value};
use std::fs;

fn save(root: &Path, relative: &str, data: Value) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data.to_string()).unwrap();
}

fn boxes(names: &[&str]) -> Value {
    let parts: Vec<_> = names
        .iter()
        .map(|name| {
            json!({
                "name": name, "shape":{"type":"box","size":[1,1,1]}, "color":"#336699"
            })
        })
        .collect();
    json!({"version":1, "name":"test", "parts":parts})
}

fn component(root: &Path, id: &str, end: u64, name: &str) {
    let folder = format!("components/{id}");
    save(
        root,
        &format!("{folder}/status.json"),
        json!({"attempts":2, "status":"accepted"}),
    );
    save(
        root,
        &format!("{folder}/02/agent.timing.json"),
        json!({"end_ms":end}),
    );
    save(root, &format!("{folder}/02/scene.json"), boxes(&[name]));
}

fn colors(frame: &Frame, paint: Paint) -> Vec<String> {
    frame
        .scene(paint)
        .unwrap()
        .parts
        .into_iter()
        .map(|p| p.color.unwrap())
        .collect()
}

#[test]
fn follows_accepted_jobs_then_replays_original_scenes_in_plan_order() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    save(
        root,
        "team.json",
        json!({"name":"Table","jobs":[{"id":"legs"},{"id":"surface"}]}),
    );
    save(
        root,
        "components/legs/status.json",
        json!({"status":"running"}),
    );
    save(root, "source/components/legs/scene.json", boxes(&["left"]));
    component(root, "surface", 17, "top");
    let first = scan(root).unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].id, "components/surface/02");
    assert_eq!(colors(&first[0], Paint::Owners), ["#eb913f"]);
    component(root, "legs", 50, "left");
    save(root, "source/components/legs/scene.json", boxes(&["later"]));
    save(
        root,
        "rounds/01/scene.json",
        boxes(&["top", "left", "trim"]),
    );
    let timeline = scan(root).unwrap();
    assert_eq!(timeline[0], first[0]);
    assert_eq!(timeline.len(), 3);
    let assembly = timeline[1].scene(Paint::Original).unwrap();
    assert_eq!(assembly.name, "Table");
    assert_eq!(assembly.parts[0].name, "left");
    assert_eq!(assembly.parts[1].name, "top");
    assert_eq!(
        colors(&timeline[2], Paint::Owners),
        ["#eb913f", "#31a495", "#a1abb8"]
    );
    assert_eq!(colors(&timeline[2], Paint::Original), ["#336699"; 3]);
    assert_eq!(scan(root).unwrap(), timeline);
    assert!(serde_json::to_value(timeline).unwrap()[0]
        .get("components")
        .is_none());
}

#[test]
fn audits_visible_geometry_without_claiming_missing_workers_failed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    save(
        root,
        "team.json",
        json!({"jobs":[{"id":"core"},{"id":"trim"}]}),
    );
    save(
        root,
        "measurements.json",
        json!({"frame":"Y up","checks":[
            {"label":"Width","parts":"piece.*","metric":"size","axis":"x","target":2,"tolerance":0.1,"basis":"brief"},
            {"label":"Count","parts":"piece.*","metric":"count","target":2,"tolerance":0,"basis":"brief"},
            {"label":"Trim","parts":"piece.trim","metric":"count","target":1,"tolerance":0,"basis":"brief"},
            {"label":"Span","parts":"*","metric":"span","axis":"x","target":1,"tolerance":0,"basis":"brief"}
        ]}),
    );
    component(root, "core", 1, "piece.body");
    component(root, "trim", 2, "piece.trim");
    let mut frames = scan(root).unwrap();
    assert!(frames[0].measures.is_empty());
    frames[0].inspect().unwrap();
    frames[0].inspect().unwrap();
    assert_eq!(frames[0].measures.len(), 1);
    assert_eq!(frames[0].measures[0].value, "1 m · target 2 ± 0.1 m");
    assert!(!frames[0].measures[0].pass);
    assert_eq!(frames[0].issues.len(), 1);
    frames[1].inspect().unwrap();
    assert_eq!(frames[1].measures.len(), 4);
    assert!(frames[1].measures[1..].iter().all(|m| m.pass));
}

#[path = "replay_tests.rs"]
mod replay;
