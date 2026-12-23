use super::{close, scene, slab, touching};
use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn invoke(root: &Path, flags: &[&str], success: bool) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_feta"))
        .current_dir(root)
        .args(["visualize", "current.json"])
        .args(flags)
        .args(["-o", "review.html"])
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{flags:?} {out:?}");
    if success {
        serde_json::from_slice(&out.stdout).unwrap()
    } else {
        Value::Null
    }
}

fn page(root: &Path) -> Value {
    let html = fs::read_to_string(root.join("review.html")).unwrap();
    assert!(!html.contains("Before</script>"));
    assert!(!html.contains("old</script>"));
    let (_, payload) = html.split_once("type=\"application/json\">").unwrap();
    serde_json::from_str(payload.split_once("</script>").unwrap().0).unwrap()
}

#[test]
fn comparison_matches_normalized_parts_by_name_and_keeps_current_editable() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let removed = "old</script><b>";
    let mut rail = slab("rail", 0.03, 0., 0.01);
    rail["color"] = json!("#abcdef");
    let mut before = scene(vec![
        json!({"name":"base","unit":"mm","shape":{"type":"box","center":[0,0,0],"size":[20,20,20]}}),
        slab("cap", 0., 0.012, 0.004),
        rail.clone(),
        slab(removed, -0.03, 0., 0.01),
    ]);
    before["name"] = json!("Before</script><b>");
    rail["color"] = json!("#123456");
    let current = scene(vec![
        rail,
        slab("base", 0., 0., 0.02),
        slab("cap", 0., 0.013, 0.006),
        slab("new", -0.03, 0., 0.01),
    ]);
    fs::write(root.join("before.json"), before.to_string()).unwrap();
    let source = root.join("current.json");
    fs::write(&source, current.to_string()).unwrap();
    let flags = ["--compare", "before.json"];
    let report = invoke(root, &flags, true);
    let expected = json!({
        "added":["new"],"removed":[removed],"changed":["cap","rail"],
        "geometry":["cap"],"appearance":["rail"],"unchanged":1,"reordered":true
    });
    let data = page(root);
    for (key, value) in expected.as_object().unwrap() {
        assert_eq!(&report["comparison"][key], value, "{key}");
        assert_eq!(&data["comparison"][key], value, "{key}");
    }
    let summary = report.to_string();
    assert!(!summary.contains("\"positions\"") && !summary.contains("\"indices\""));
    assert!(report["comparison"].get("parts").is_none());
    assert!(report["comparison"].get("beforeVerification").is_none());
    assert!(data["comparison"].get("beforeVerification").is_none());
    assert_eq!(data["comparison"]["name"], before["name"]);
    let old = &data["comparison"]["parts"];
    assert_eq!(old.as_array().unwrap().len(), 4);
    assert!(!old[0]["positions"].as_array().unwrap().is_empty());
    assert!(!old[2]["indices"].as_array().unwrap().is_empty());
    assert_eq!(old[0]["positions"], data["parts"][1]["positions"]);
    assert_ne!(old[1]["positions"], data["parts"][2]["positions"]);
    assert_eq!(old[2]["color"], "#abcdef");
    assert_eq!(old[2]["indices"], data["parts"][0]["indices"]);
    assert_eq!(old[3]["name"], removed);
    let session = feta::operations::read_scene(&source).unwrap();
    assert_eq!(
        data["source"],
        serde_json::to_value(session.scene()).unwrap()
    );
    assert_eq!(fs::read_to_string(source).unwrap(), current.to_string());
    assert_eq!(
        fs::read_to_string(root.join("before.json")).unwrap(),
        before.to_string()
    );
    fs::write(root.join("review.html"), "keep me").unwrap();
    invoke(root, &flags, false);
    assert_eq!(
        fs::read_to_string(root.join("review.html")).unwrap(),
        "keep me"
    );
}

fn checks(name: &str) -> String {
    json!({"checks":[{"name":name,"unit":"mm","points":[[0,15,0]],"tolerance":0.01}]}).to_string()
}

#[test]
fn comparison_measures_the_same_target_on_both_revisions_in_either_flag_order() {
    for flags in [
        ["--checks", "checks.json", "--compare", "before.json"],
        ["--compare", "before.json", "--checks", "checks.json"],
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut current = touching("lid");
        fs::write(root.join("before.json"), current.to_string()).unwrap();
        current["parts"][1]["shape"]["center"][1] = json!(0.013);
        fs::write(root.join("current.json"), current.to_string()).unwrap();
        fs::write(root.join("checks.json"), checks("lid")).unwrap();
        let report = invoke(root, &flags, true);
        let data = page(root);
        let old = &report["comparison"]["beforeVerification"];
        assert_eq!(data["comparison"]["beforeVerification"], *old);
        assert_eq!(data["verification"], report["verification"]);
        assert_eq!(old["pass"], false);
        assert_eq!(report["verification"]["pass"], true);
        close(
            old["parts"][0]["native"]["maxErrorMm"].as_f64().unwrap(),
            1.,
        );
        for surface in ["native", "packed"] {
            assert_eq!(old["parts"][0][surface]["outsideTolerance"], 1);
            assert_eq!(
                data["verification"]["parts"][0][surface]["outsideTolerance"],
                0
            );
        }
    }
}

#[test]
fn comparison_rejects_ambiguous_flags_and_checks_missing_from_either_scene() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("before.json"), touching("old").to_string()).unwrap();
    fs::write(root.join("current.json"), touching("lid").to_string()).unwrap();
    fs::write(root.join("checks.json"), checks("base")).unwrap();
    for flags in [
        ["--compare", "before.json", "--compare", "current.json"],
        ["--checks", "checks.json", "--checks", "checks.json"],
        ["--compare", "before.json", "--unknown", "checks.json"],
    ] {
        invoke(root, &flags, false);
        assert!(!root.join("review.html").exists());
    }
    invoke(root, &["--compare"], false);
    assert!(!root.join("review.html").exists());
    for name in ["lid", "old"] {
        fs::write(root.join("checks.json"), checks(name)).unwrap();
        invoke(
            root,
            &["--compare", "before.json", "--checks", "checks.json"],
            false,
        );
        assert!(!root.join("review.html").exists());
    }
}
