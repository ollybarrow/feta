//! Emit a local MCP server entry without reading or changing client settings.
use feta::operations::Fault;
use serde_json::{json, Value};
use std::env;

const USAGE: &str =
    "feta mcp config <claude|claude-code|claude-desktop|cursor|gemini|vscode|codex> [--compact|--discover]";

pub fn run(args: &[String]) -> Result<Value, Fault> {
    if args.is_empty() || args == ["-h"] || args == ["--help"] {
        return Ok(json!({
            "usage": USAGE,
            "clients": {
                "claude": "Claude Code or Claude Desktop",
                "claude-code": ".mcp.json",
                "claude-desktop": "claude_desktop_config.json",
                "cursor": ".cursor/mcp.json",
                "gemini": ".gemini/settings.json",
                "vscode": ".vscode/mcp.json",
                "codex": "~/.codex/config.toml"
            },
            "instructions": "Run the installed Feta executable on the machine hosting the MCP client. Merge the feta entry into the chosen settings file and restart the client. This command only prints configuration."
        }));
    }
    let (client, server_args) = match args {
        [client] => (client, &["mcp"][..]),
        [client, flag] if flag == "--compact" => (client, &["mcp", "--compact"][..]),
        [client, flag] if flag == "--discover" => (client, &["mcp", "--discover"][..]),
        _ => return Err(USAGE.into()),
    };
    let exe = env::current_exe()?;
    let command = exe
        .to_str()
        .ok_or("MCP configuration needs a UTF-8 executable path")?;
    match client.as_str() {
        "claude" | "claude-code" | "claude-desktop" | "cursor" | "gemini" => {
            Ok(json!({"mcpServers":{"feta":{"command":command,"args":server_args}}}))
        }
        "vscode" => Ok(json!({"servers":{"feta":{
            "type":"stdio","command":command,"args":server_args
        }}})),
        "codex" => {
            // Basic TOML strings accept JSON escapes, but DEL must also be escaped.
            let command = serde_json::to_string(command)?.replace('\u{7f}', "\\u007f");
            let args = serde_json::to_string(server_args)?;
            Ok(json!({
                "toml":format!("[mcp_servers.feta]\ncommand = {command}\nargs = {args}\n"),
                "usage":"Merge the decoded toml string into ~/.codex/config.toml. Replace any existing [mcp_servers.feta] section."
            }))
        }
        _ => Err(format!("Unknown MCP client {client:?}. Run {USAGE}").into()),
    }
}
