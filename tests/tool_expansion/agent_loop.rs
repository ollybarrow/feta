//! Exercise real protocol boundaries and every example on an empty connection.
use super::{json, Server, Value};

#[test]
fn agent_examples_run_and_return_identical_results_in_both_transports() {
    let mut lines = Server::launch(&["serve"]);
    let mut mcp = Server::launch(&["mcp", "--discover"]);
    for name in [
        "scene_context",
        "change_impact",
        "select_parts",
        "review_intent",
        "repair_visual",
    ] {
        let lookup = mcp.call("discover_tools", json!({"name":name}));
        let spec = &lookup["result"]["structuredContent"];
        assert_eq!(spec["group"], "agents");
        let args = &spec["tool"]["inputSchema"]["examples"][0];
        assert!(args.is_object(), "{name}");
        let expected = lines.ask(json!({"op":name,"args":args}));
        assert_eq!(expected["ok"], true, "{name} {expected}");
        let reply = mcp.invoke(name, args.clone());
        assert_eq!(reply["result"]["isError"], false, "{name}: {reply}");
        assert_eq!(reply["result"]["structuredContent"], expected["result"]);
        assert_eq!(expected["result"]["revision"], 0);
    }
}

#[test]
fn a_proposed_repair_is_equivalent_in_full_compact_and_discovery_modes() {
    let scene: Value =
        serde_json::from_str(include_str!("../../examples/vision/panel.json")).unwrap();
    for start in [&["mcp"][..], &["mcp", "--compact"], &["mcp", "--discover"]] {
        let mut mcp = Server::launch(start);
        let mut run = |name: &str, args: Value| {
            let response = if start.contains(&"--discover") {
                mcp.invoke(name, args)
            } else {
                mcp.call(name, args)
            };
            assert_eq!(response["result"]["isError"], false, "{name}: {response}");
            response["result"]["structuredContent"].clone()
        };
        let loaded = run("load", json!({"scene":scene}));
        let pick = run(
            "select_parts",
            json!({"query":"slider in front of the LED"}),
        );
        assert_eq!(pick["matches"][0]["name"], "cover");
        let result = run(
            "repair_visual",
            json!({
                "ifRevision":loaded["revision"],
                "visual":{"target":[0,0,0],"frameWidthM":0.128,"requiredParts":["status"],"minVisibleFraction":1},
                "move":{"part":pick["matches"][0]["name"],"axis":"x","minMm":0,"maxMm":11,"stepMm":1}
            }),
        );
        assert_eq!(result["status"], "proposed");
        let mut args = result["transaction"]["args"].clone();
        args["impact"] = json!({"artifacts":[{"name":"panel.glb"}]});
        args["dryRun"] = json!(true);
        let dry = run("transaction", args.clone());
        assert_eq!(dry["revision"], 1);
        assert_eq!(dry["pass"], true);
        assert_eq!(dry["committed"], false);
        assert_eq!(dry["impact"]["staleArtifacts"], json!(["panel.glb"]));
        args["dryRun"] = json!(false);
        let applied = run("transaction", args);
        assert_eq!(applied["revision"], 2);
        assert_eq!(applied["committed"], true);
        let delta = run("scene_context", json!({"baseline":scene}));
        assert_eq!(delta["total"], 1);
        assert_eq!(delta["parts"][0]["name"], "cover");
        assert_eq!(delta["parts"][0]["center"][0], 41.0);
    }
}
