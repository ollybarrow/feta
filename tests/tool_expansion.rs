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
fn search_ranks_across_groups_before_pagination() {
    let mut s = Session::default();
    let mut discover = |args| run(&mut s, "discover_tools", args).unwrap();
    let all = discover(json!({"query":"clearance"}));
    let order = all["ranked"].as_array().unwrap();
    assert!(all["groups"].as_object().unwrap().len() > 1);
    assert_eq!(all["total"], order.len());
    let summary = discover(json!({"query":"clearance","summary":true}));
    assert_eq!(summary["counts"], all["counts"]);
    assert_eq!(summary["total"], all["total"]);
    assert!(summary.get("ranked").is_none() && summary.get("groups").is_none());

    for (offset, name) in order.iter().enumerate() {
        assert!(name.is_string());
        let page = discover(json!({"query":"clearance","limit":1,"offset":offset}));
        assert_eq!(page["counts"], all["counts"]);
        assert_eq!(page["total"], all["total"]);
        assert_eq!(page["ranked"], json!([name]));
        assert_eq!(flatten(&page), vec![name.clone()]);
        let next = (offset + 1 < order.len()).then_some((offset + 1) as u64);
        assert_eq!(page["nextOffset"].as_u64(), next);
    }
    let filtered = discover(json!({"query":"clearance","group":"spatial"}));
    assert_eq!(filtered["ranked"], all["groups"]["spatial"]);
    assert_eq!(filtered["total"], all["counts"]["spatial"]);
    assert_eq!(filtered["counts"].as_object().unwrap().len(), 1);
}

#[test]
fn literal_search_requires_every_substring() {
    let mut s = Session::default();
    let mut literal = |query| {
        run(
            &mut s,
            "discover_tools",
            json!({"mode":"literal","query":query}),
        )
        .unwrap()
    };
    let page = literal("INSPECT geom");
    assert!(page.get("ranked").is_none());
    assert!(flatten(&page).contains(&json!("inspect_geometry")));
    assert!(flatten(&literal("inspect nonexistentword")).is_empty());
    assert_eq!(literal("SOLVE_sketch")["groups"]["cad"][0], "solve_sketch");
}

#[test]
fn discovery_routes_tasks_and_keeps_nearby_intents_distinct() {
    let mut session = Session::default();
    for (query, expected) in [
        ("plan a workflow", "plan_design"),
        ("run the workflow", "run_workflow"),
        ("save project", "save_project"),
        ("resume my project", "resume_project"),
        ("list projects", "list_projects"),
        ("check for wrong units", "check_scale"),
        ("disassemble", "plan_disassembly"),
        ("Take this speaker apart!", "plan_disassembly"),
        ("show me an exploded view", "exploded_view"),
        ("Check for collisions", "detect_interference"),
        ("Is this watertight?", "inspect_geometry"),
        ("3D print this", "print"),
        ("fit four copies on the printer bed", "print_bed_layout"),
        ("check sliced G-code", "inspect_print"),
        ("distance between parts", "measure_between"),
        ("make a door hinge", "make_hinge"),
        ("route the cable harness", "wiring"),
        ("voltage drop along the wire", "electrical_wire_drop"),
        ("remove the background", "preview"),
        ("render a transparent 4K PNG", "render"),
        ("import STEP", "cad_import"),
        ("export precision STEP", "cad_build"),
        ("export faceted STEP", "export"),
        ("reduce the GLB file size", "optimize"),
        ("make this part half the size", "scene_scale"),
        ("solve-sketch", "solve_sketch"),
        ("measureBetween", "measure_between"),
        ("disasembly", "plan_disassembly"),
        ("detect_interfernce", "detect_interference"),
        ("transparant png", "preview"),
    ] {
        let result = run(
            &mut session,
            "discover_tools",
            json!({"query":query,"limit":1}),
        )
        .unwrap();
        assert_eq!(result["ranked"], json!([expected]), "{query}: {result}");
    }
    let multi = run(
        &mut session,
        "discover_tools",
        json!({"query":"check interference and show an exploded view","limit":3}),
    )
    .unwrap();
    let names = multi["ranked"].as_array().unwrap();
    assert!(names.contains(&json!("detect_interference")));
    assert!(names.contains(&json!("exploded_view")));
}

#[test]
fn discovery_never_dispatches_or_corrects_an_action() {
    let mut s = Session::default();
    let call = |s: &mut Session, args| run(s, "discover_tools", args);
    let catalogue = call(&mut s, json!({})).unwrap();
    for name in flatten(&catalogue) {
        let result = call(&mut s, json!({"query":name,"limit":1})).unwrap();
        assert_eq!(result["ranked"][0], name);
    }
    for query in [
        "the a and it",
        "?!",
        "weather forecast for tomorrow",
        "qzxvpkld",
    ] {
        let empty = call(&mut s, json!({"query":query})).unwrap();
        assert_eq!(empty["ranked"], json!([]));
        assert_eq!(empty["total"], 0);
        assert_eq!(empty["groups"], json!({}));
    }
    let long = "a".repeat(4097);
    for args in [
        json!({"query":long}),
        json!({"query":true}),
        json!({"name":"detect_interfernce"}),
        json!({"name":"inspect","mode":"smart"}),
    ] {
        assert!(call(&mut s, args).is_err());
    }
    assert_eq!(
        run(&mut s, "detect_interfernce", json!({}))
            .unwrap_err()
            .code,
        "unknown_operation"
    );
    assert_eq!(s.revision, 0);
}

#[test]
fn cli_rankings_share_the_session_search_contract() {
    let result = Command::new(env!("CARGO_BIN_EXE_feta"))
        .args(["tools", "take", "this", "speaker", "apart", "--details"])
        .env("FETA_UPDATE_CHECK", "0")
        .output()
        .unwrap();
    assert!(result.status.success());
    let page: Value = serde_json::from_slice(&result.stdout).unwrap();
    let response = run(
        &mut Session::default(),
        "discover_tools",
        json!({"query":"take this speaker apart","limit":5,"details":true}),
    )
    .unwrap();
    assert_eq!(page, response);
    assert_eq!(page["ranked"][0], "plan_disassembly");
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
fn ranked_discovery_is_read_only_and_identical_on_both_transports() {
    let mut lines = Server::launch(&["serve"]);
    let mut mcp = Server::launch(&["mcp", "--discover"]);
    let args = json!({"query":"check for collisions","details":true,"limit":1});
    let response = lines.ask(json!({"op":"discover_tools","args":args}));
    assert_eq!(response["ok"], true);
    let result = &response["result"];
    let reply = mcp.call("discover_tools", args);
    assert_eq!(reply["result"]["isError"], false);
    assert_eq!(&reply["result"]["structuredContent"], result);
    assert_eq!(result["ranked"], json!(["detect_interference"]));
    let item = &result["groups"]["spatial"][0];
    assert_eq!(item["name"], result["ranked"][0]);
    assert_eq!(item["readOnly"], true);
    assert!(item["description"].is_string() && item["required"].is_array());
    let matched = item["matched"].as_array().unwrap();
    assert!(!matched.is_empty() && matched.iter().all(Value::is_string));
    let state = lines.ask(json!({"op":"inspect"}));
    assert_eq!(state["result"]["revision"], 0);
    assert_eq!(
        mcp.invoke("inspect", json!({}))["result"]["structuredContent"],
        state["result"]
    );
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
