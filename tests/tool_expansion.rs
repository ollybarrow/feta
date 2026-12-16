use feta::{operations::run, session::Session};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdout, Command, Stdio},
};

const GROUPS: &[&str] = &[
    "components",
    "profiles",
    "construction",
    "mechanics",
    "electrical",
    "modelling",
    "print_design",
    "design",
    "disassembly",
    "coordination",
    "part_library",
    "vision",
    "production",
    "physics",
    "feedback",
];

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
        json!({"summary":true,"limit":1}),
    ] {
        assert!(discover(a).is_err());
    }
}

// Read one response at a time. The full MCP listing and some modelling
// outputs are larger than the OS pipe buffer.
struct Server(Child, BufReader<ChildStdout>, tempfile::TempDir);
impl Server {
    fn launch(args: &[&str]) -> Self {
        let memory = tempfile::tempdir().unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_feta"))
            .args(args)
            .env("FETA_MEMORY_DIR", memory.path())
            .env_remove("FETA_SPECIALIST_WORKER")
            .env("FETA_UPDATE_CHECK", "0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let mut server = Self(child, BufReader::new(stdout), memory);
        if args[0] == "mcp" {
            let result=server.ask(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","clientInfo":{"name":"test","version":"1"},"capabilities":{}}}));
            assert_eq!(result["result"]["protocolVersion"], "2025-11-25");
            server.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        }
        server
    }
    fn send(&mut self, request: Value) {
        writeln!(self.0.stdin.as_mut().unwrap(), "{request}").unwrap();
    }
    fn ask(&mut self, request: Value) -> Value {
        self.send(request);
        let mut line = String::new();
        self.1.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }
    fn call(&mut self, name: &str, args: Value) -> Value {
        self.ask(json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":name,"arguments":args}}))
    }
    fn invoke(&mut self, name: &str, args: Value) -> Value {
        self.call("call_tool", json!({"name":name,"arguments":args}))
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        self.0.wait().unwrap();
        assert!(self.2.path().read_dir().unwrap().next().is_none());
    }
}

#[test]
fn every_new_example_runs_on_empty_sessions_on_both_transports() {
    let mut lines = Server::launch(&["serve"]);
    let mut mcp = Server::launch(&["mcp", "--discover"]);
    let listing = mcp.ask(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    let tools = listing["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 4);
    assert!(listing.to_string().len() < 4096);
    assert!(tools
        .iter()
        .any(|t| t["name"] == "call_tool" && t.get("annotations").is_none()));
    let groups = mcp.call("discover_tools", json!({"details":true}))["result"]["structuredContent"]
        ["groups"]
        .take();
    let mut count = 0;
    for &category in GROUPS {
        let entries = groups[category].as_array().unwrap();
        assert!(!entries.is_empty());
        for entry in entries {
            let name = entry["name"].as_str().unwrap();
            let may_write = matches!(
                name,
                "prepare_production"
                    | "learn_from_feedback"
                    | "benchmark_agent"
                    | "run_engineering_team"
            );
            assert_eq!(entry["readOnly"], !may_write, "{name}");
            let input =
                mcp.call("tool_schema", json!({"name":name}))["result"]["structuredContent"].take();
            let args = &input["examples"][0];
            assert!(args.is_object(), "{name}");
            let response = lines.ask(json!({"id":3,"op":name,"args":args}));
            assert_eq!(response["ok"], true, "{name} {response}");
            let other = mcp.invoke(name, args.clone());
            let reply = &other["result"];
            let mut result = reply["structuredContent"].clone();
            if name == "prepare_production" {
                assert_eq!(
                    reply["content"][0]["resource"]["mimeType"],
                    "application/zip"
                );
                result["dataBase64"] = reply["content"][0]["resource"]["blob"].clone();
            } else {
                assert_eq!(reply["isError"], false, "{name} {other}");
            }
            assert_eq!(result["revision"], 0, "{name}");
            assert!(result.as_object().unwrap().len() > 1, "{name}");
            assert_eq!(result, response["result"], "{name}");
            count += 1;
        }
    }
    assert!(count >= 250);
}

#[test]
fn discovery_routes_writes_images_files_and_conflicts_and_rejects_nested_calls() {
    let mut mcp = Server::launch(&["mcp", "--discover"]);
    let part = json!({"name":"base","shape":{"type":"box","size":[0.1,0.02,0.1]}});
    let result = mcp.invoke("put", json!({"part":part,"ifRevision":0}));
    assert_eq!(result["result"]["structuredContent"]["revision"], 1);
    let image = mcp.invoke("preview", json!({"size":64}));
    assert_eq!(image["result"]["content"][0]["type"], "image");
    let file = mcp.invoke("export", json!({"format":"glb"}));
    assert_eq!(
        file["result"]["content"][0]["resource"]["mimeType"],
        "model/gltf-binary"
    );
    let stale = mcp.invoke("remove", json!({"name":"base","ifRevision":0}));
    assert_eq!(
        stale["result"]["structuredContent"]["error"]["code"],
        "revision_conflict"
    );
    for invalid in [
        mcp.invoke("call_tool", json!({"name":"undo","arguments":{}})),
        mcp.call(
            "call_tool",
            json!({"name":"undo","arguments":{},"ifRevision":0}),
        ),
        mcp.call("call_tool", json!({"name":"undo","arguments":null})),
        mcp.call("undo", json!({})),
    ] {
        assert_eq!(invalid["error"]["code"], -32602, "{invalid}");
    }
    assert_eq!(
        mcp.invoke("inspect", json!({}))["result"]["structuredContent"]["revision"],
        1
    );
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
