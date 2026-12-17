#[path = "tool_expansion/search.rs"]
mod search;
#[path = "tool_expansion/transports.rs"]
mod transports;

use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::process::Command;

fn flatten(page: &Value) -> Vec<Value> {
    page["groups"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|v| v.as_array().unwrap().iter().cloned())
        .collect()
}

#[test]
fn discovery_pages_round_trip_and_filter_before_counting() {
    let mut s = Session::default();
    let mut discover = |args| run(&mut s, "discover_tools", args);
    let all = discover(json!({})).unwrap();
    assert!(all.get("ranked").is_none());
    let by_group = discover(json!({"mode":"literal","query":"scene","group":"scene"})).unwrap();
    assert_eq!(by_group["groups"]["scene"], all["groups"]["scene"]);
    let summary = discover(json!({"summary":true})).unwrap();
    assert_eq!(summary["total"], flatten(&all).len());
    assert!(summary.get("groups").is_none());
    let mut seen = Vec::new();
    let mut offset = 0;
    loop {
        let page = discover(json!({"limit":17,"offset":offset})).unwrap();
        let names = flatten(&page);
        assert!(names.len() <= 17);
        seen.extend(names);
        let Some(next) = page["nextOffset"].as_u64() else {
            break;
        };
        assert_eq!(next, offset + 17);
        offset = next;
    }
    assert_eq!(seen, flatten(&all));
    let found =
        discover(json!({"group":"print_design","query":"RESIN","limit":1,"details":true})).unwrap();
    assert!(found["total"].as_u64().unwrap() >= 3);
    assert_eq!(found["counts"]["print_design"], found["total"]);
    assert_eq!(found["groups"]["print_design"][0]["readOnly"], true);
    for a in [
        json!({"limit":0}),
        json!({"limit":101}),
        json!({"offset":-1}),
        json!({"name":"load","offset":1}),
        json!({"name":"detect interference"}),
        json!({"mode":"unknown","query":"clearance"}),
        json!({"summary":true,"limit":1}),
    ] {
        assert!(discover(a).is_err());
    }
}

#[test]
fn discovery_config_for_each_client() {
    for name in [
        "codex",
        "claude",
        "claude-code",
        "claude-desktop",
        "gemini",
        "vscode",
        "cursor",
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_feta"))
            .args(["mcp", "config", name, "--discover"])
            .env("FETA_UPDATE_CHECK", "0")
            .output()
            .unwrap();
        assert!(output.status.success());
        let v: Value = serde_json::from_slice(&output.stdout).unwrap();
        if name == "codex" {
            assert!(v["toml"]
                .as_str()
                .unwrap()
                .contains(r#"args = ["mcp","--discover"]"#));
        } else {
            let key = if name == "vscode" {
                "servers"
            } else {
                "mcpServers"
            };
            assert_eq!(v[key]["feta"]["args"], json!(["mcp", "--discover"]));
        }
    }
}
