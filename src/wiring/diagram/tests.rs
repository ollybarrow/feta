use super::*;
use serde_json::json;

#[test]
fn wire_and_pin_labels_remain_text() {
    let doc = svg(&json!({
        "name":"A & B",
        "pass":false,
        "total_cut_mm":21.5,
        "connectors":[{"name":"Jack","kind":"plug","pins":[
            {"name":"<P1>","net":"Rx","wire":null},{"name":"SPARE","net":null}
        ]}],
        "wires":[{"name":"</text><script>", "from":"J1.1","to":"J2.1","net":"Rx",
            "color":"#e09f22","awg":22,"diameter_mm":1.5,"route_mm":18,"cut_mm":21.5}]
    }));
    for expected in [
        "A &amp; B",
        "&lt;P1&gt;",
        "&lt;script&gt;",
        "1 wire   /   1 connector",
        "No wire",
        "Unused",
        "J1.1",
        "J2.1",
        "#e09f22",
        "22 AWG",
        "Ø 1.5",
        "21.5 mm total cut",
        "report.json",
    ] {
        assert!(doc.contains(expected), "{expected}");
    }
    assert!(!doc.contains("<script"));
    let mut reader = quick_xml::Reader::from_str(&doc);
    while reader.read_event().unwrap() != quick_xml::events::Event::Eof {}
}

#[test]
fn wrapping_retains_long_unicode_identifiers_and_grows_the_row() {
    let name = "Únicode 1234 & connector端子".repeat(2);
    let wrapped = wrap(&name, 17);
    assert_eq!(wrapped.concat(), name);
    assert!(wrapped.len() > 1);
    for line in wrapped {
        assert!(
            line.chars()
                .map(|c| if c.is_ascii() { 1 } else { 2 })
                .sum::<usize>()
                <= 17
        );
    }
    let mut s = String::new();
    let short = wire_row(&mut s, 0, &json!({"name":"W1","color":"url(#unsafe)"}));
    let long = wire_row(&mut s, 0, &json!({"name":name,"net":name}));
    assert!(long > short);
    assert!(!s.contains("url("));
    assert!(svg(&json!({"wires":[]})).contains("No wires defined"));
}
