# Feta for Claude Code

@AGENTS.md

Use the SessionStart update result once per chat. If there is no startup result, call `check_update` or run the fallback command in AGENTS.md unless disabled. For a small tool list use `feta mcp --discover`. Search with `discover_tools`, request `tool_schema` by name and invoke the chosen operation through `call_tool`. Use `--compact` for separate permissions per operation. See [agent setup](docs/agent-interfaces.md).
