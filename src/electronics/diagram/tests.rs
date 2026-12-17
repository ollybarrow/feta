use super::*;
use serde_json::json;

#[test]
fn shows_logical_groups_and_escapes_labels() {
    let plan = json!({"name":"A <board>","components":[
        {"reference":"J1","value":"Power & data","pads":[{"pin":"A","net":"0V"},{"pin":"2","net":""}]},
        {"reference":"C1","value":"</text><script>","pads":[{"pin":"1","net":"0V"}]}],
        "traces":[{"net":"orphan"}]});
    let doc = svg(&plan);
    assert!(doc.contains("J1.A    C1.1"));
    assert!(doc.contains("Unassigned"));
    assert!(doc.contains("No pads"));
    assert!(doc.contains("Power &amp; data"));
    assert!(!doc.contains("<script>"));
    assert!(doc.contains("A &lt;board&gt;"));
}

#[test]
fn wraps_multibyte_values_without_truncating() {
    let long = "αβ".repeat(60);
    let split = lines(&long, 13);
    assert_eq!(split.concat(), long);
    assert!(split.iter().all(|s| s.chars().count() <= 6));
    assert!(svg(&json!({})).contains("No named nets"));
}
