# Feta for Claude Code

@AGENTS.md

Use the SessionStart update result once per chat. If there is no startup result, call `check_update` or run the fallback command in AGENTS.md unless disabled. For a lean tool list use `feta mcp --compact` and request `tool_schema` by name when needed. See [agent setup](docs/agent-interfaces.md).
