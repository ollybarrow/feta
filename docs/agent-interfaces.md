# Agent interfaces

Build the [current executable](first-model.md#build-the-current-cli) for MCP and JSON Lines. For multiple connections working on the same model, use the [history tool](model-history.md#use-a-shared-project-from-mcp-or-json-lines).

## Connect your client

After building Feta, run the executable you want the client to launch. The command prints configuration using the absolute executable path. Merge the `feta` entry with existing settings, preserve other servers and hooks, then reload the client. Feta leaves your settings untouched.

```sh
target/release/feta mcp config claude-code --discover
```

| Argument to `feta mcp config` | Destination | Entry |
| --- | --- | --- |
| `claude-code` or `claude` | Project `.mcp.json` | `mcpServers.feta` |
| `claude-desktop` | `claude_desktop_config.json` | `mcpServers.feta` |
| `cursor` | `.cursor/mcp.json` | `mcpServers.feta` |
| `gemini` | `.gemini/settings.json` | `mcpServers.feta` |
| `vscode` | `.vscode/mcp.json` | `servers.feta` |
| `codex` | `~/.codex/config.toml` | Decode the JSON `toml` string, e.g. with `jq -r .toml`, and merge the `[mcp_servers.feta]` section |

To try it in a chat, ask the agent to create a 100 × 60 × 10 mm box named base, inspect the dimensions, preview it and return a GLB. The agent can set [`unit`](units.md) to `mm` on the part and verify the spans with [`check_scale`](check-scale.md). Keep the same connection until export. To have Feta launch the agents itself, see [Studio and Team](studio.md#choose-an-agent).

### Continue across sessions

Use [`plan_design` and `run_workflow`](intelligence-tools.md#run-a-workflow) for checks on a copy. To keep a handoff on request, use [`save_project`](project-memory.md). A client with the same local memory directory can call `resume_project`. Review the returned data before explicitly loading geometry or running a workflow. See the [CLI walkthrough](task-cli.md) for a complete round trip.

## Chat update checks

This checkout includes project `SessionStart` hooks for [Claude Code](../.claude/settings.json), [Codex](../.codex/hooks.json) and [Gemini CLI](../.gemini/settings.json). On hosts that trust the project and enable command hooks, they run [scripts/chat-start.sh](../scripts/chat-start.sh) with a POSIX shell. Codex can require separate approval of the hook. Review the command and script before trusting it. They apply to chats in this project. No global hooks are installed. Without a built CLI the script checks the checkout's HEAD against GitHub main.

Start Claude Code in the repository root to load both the project settings and instructions. Some versions skip them when launched inside a subdirectory. If you want to stay in a subdirectory, point Claude Code to the hook configuration explicitly.

```sh
claude --settings "$(git rev-parse --show-toplevel)/.claude/settings.json"
```

Each new MCP connection checks GitHub on initialization. A server cannot detect a new chat on a reused connection. In that case the host or agent should call `check_update` with `{}` once at the start of each chat if no fresh hook result is available. The MCP instructions and [project guidance](../AGENTS.md) include this step. To check directly, use any of these commands.

```sh
target/release/feta check-update
target/release/feta check-update --hook
printf '%s\n' '{"op":"check_update"}' | target/release/feta serve
```

The CLI compares semantic versions with the [latest stable release](https://github.com/ollybarrow/feta/releases/latest). Development builds also compare their build commit with [main](https://github.com/ollybarrow/feta/tree/main). A different hash can mean local changes or a fork. Check the history before updating. No check changes files in the checkout, pulls commits or installs software.

The requests use `curl` over HTTPS to the public GitHub API, with about a two-second timeout. No chat text, project files or API tokens are required. Offline, missing `curl` and rate-limited checks return `unavailable` and modeling can continue. Set `FETA_UPDATE_CHECK=0` in the host's environment to disable checks.

## MCP

Use [task search](agent-toolkit.md#search-by-task) in any MCP mode. Call `discover_tools` with `{"query":"check for collisions","details":true,"limit":3}` and inspect the first name in `ranked`. For an exact definition, send `{"name":"detect_interference"}` to `discover_tools`. Use `{"group":"cad"}` to browse CAD calls in catalogue order.

Choose the listing mode for your client. Append the same flag to `feta mcp config CLIENT` when generating a configuration.

| Server | Tools visible to the host | Best use |
| --- | --- | --- |
| `feta mcp --discover` | `discover_tools`, `tool_schema`, `call_tool`, `check_update` | Limited tool slots or context |
| `feta mcp --compact` | All operation names, short schemas and `tool_schema` | Per-operation permissions and lightweight hints |
| `feta mcp` | All operations with complete schemas | Local validation of nested arguments |

**Review the inner operation in discovery mode.** The host sees one `call_tool` permission for many operations. It can edit a scene, write to disk or start configured workers. For individual host approval rules use compact or full mode. The server checks the same operation arguments, permissions, limits and revisions in all modes.

Here are the MCP `tools/call` parameters for a discovery-mode search, schema lookup and example invocation, in order. Wrap each object in a JSON-RPC request after initialization.

```jsonl
{"name":"discover_tools","arguments":{"group":"print_design","query":"flow","details":true,"limit":3}}
{"name":"tool_schema","arguments":{"name":"print_flow_limit"}}
{"name":"call_tool","arguments":{"name":"print_flow_limit","arguments":{"layerMm":0.2,"lineWidthMm":0.45,"maxFlowMm3S":12,"speedMmS":100,"ifRevision":0}}}
```

Pass an empty `arguments` object for a parameterless operation. Supply `ifRevision` inside that inner object when the operation accepts it. `call_tool` resolves only one operation. It returns the same images, files and errors as direct calls. The [Python walkthrough](../examples/agents/clearance.py) uses this mode to design and lay out a gauge.

`feta mcp` publishes full tool schemas. `feta mcp --compact` keeps all operations and shortens the initial argument descriptions. Request `tool_schema` with `{"name":"put"}` for a full input schema in compact mode. The separate `schema` tool always describes the scene. For engineering operations with a shared filesystem, set `dir` to save large results on the server and return a summary.

The stdio server negotiates MCP 2024-11-05, 2025-03-26, 2025-06-18 or 2025-11-25. Complete `initialize` and send `notifications/initialized` before listing or calling tools. On the two earlier versions, read JSON results from text content. Newer versions also expose `structuredContent`. Check `isError` and inspect content blocks for files or images.

In MCP and JSON Lines, `{"format":"glb"}` returns Packed bytes. Request `{"format":"glb","standard":true}` for the uncompressed copy. The same option works with a server-side GLB path. Omit `standard` for every other format.

For [geometry exports](exports.md), call `export` with `{"format":"step"}` for faceted STEP (`model/step`), `{"format":"stl"}` for binary STL (`model/stl`) or `{"format":"obj"}` for OBJ (`model/obj`). The `stp` alias also returns `model.step`. For large files, use a shared path such as `{"path":"lamp.stp"}` to avoid sending the base64 payload.

Also supported by `export` are `3mf`, `ply`, `usdz`, `fbx`, `iges` (alias `igs`), `dxf`, `svg` and `pdf`. See [export formats](exports.md) for units, axes, drawing views and material support. [Parametric CAD](parametric-cad.md), [sketch solving](parametric-cad.md#solve-a-sketch) and the [engineering loop](engineering-loop.md) are available through [CAD tools](cad-tools.md) and the CLI. Load the returned scene to adopt it. Keep the editable design for future CAD edits.

Use `batch` to publish several files from the same revision to a new server directory. The response gives the directory, revision and entries from the manifest. For example, send this line to an existing JSON Lines session.

```jsonl
{"op":"batch","args":{"formats":["glb","3mf","step","pdf"],"dir":"parts","ifRevision":2}}
```

Launch `feta mcp` as a stdio server through your MCP host. Substitute the absolute path of the built executable.

```json
{"mcpServers":{"feta":{"command":"/absolute/path/to/feta","args":["mcp"]}}}
```

Each connection starts with an empty scene. Keep it open while you model. Call `schema` to discover the scene format. Use `put` for one named part or `load` for a complete scene object. `edit` applies a sparse JSON merge patch, `remove` deletes a part, and `inspect` returns measurements.

For [guarded changes](guarded-edits.md), use `scene_context` and `select_parts` to identify targets, then run `transaction` with `dryRun:true`, `ifRevision` and fixed requirements. Inspect `pass` before submitting the same proposal with `dryRun:false`. Inspect `committed` afterwards. See [recovery hints](error-recovery.md) for handling a failed call.

[`visual_review`](visual-review.md) returns text metadata and a shaded diagnostic image. The metadata includes named parts, any blockers and the coordinates of selected surfaces. Pass `images:false` to omit the image. With discovery mode, invoke it through `call_tool`.

`preview` returns an MCP image block for iso, front, side and top views. Choose `size` for a square preview of 64–768 pixels or send `{"resolution":"4k"}` for a [3840 × 2160 PNG](rendering.md#render-in-4k). The 4K preset automatically ray traces the Packed model in memory. Set `"studio":true` to enable the same renderer for square previews. Studio accepts optional `samples` from 1 to 32 and `exposure` from −20 to 20 stops. The session revision stays fixed. To receive RGBA, use `{"transparent":true}` or `{"background":"transparent"}`. Add `"studio":true,"keepShadow":true` for a shadow on transparent pixels. Use `{"background":"#151F34"}` for a fixed solid color. See [lighting and rendering](rendering.md#transparent-and-solid-backgrounds).

**Return the file to the caller.** Call `export` with `{"format":"glb"}` in the same session. The tool returns an embedded MCP resource with MIME type `model/gltf-binary` and the complete file bytes encoded as base64. An MCP host can decode the blob and attach the file using its own download or artifact interface. Use `{"format":"json"}` to return the editable source too. The client and server can have separate filesystems.

This Node.js example uses a connected MCP SDK `client` with a scene already loaded.

```js
import { writeFile } from "node:fs/promises";

const result = await client.callTool({ name: "export", arguments: { format: "glb" } });
if (result.isError) throw new Error(JSON.stringify(result.content));
const file = result.content.find(item => item.type === "resource" && item.resource.mimeType === "model/gltf-binary");
if (!file?.resource.blob) throw new Error("Missing GLB resource");
await writeFile("lamp.glb", Buffer.from(file.resource.blob, "base64"));
```

**Write to a shared filesystem.** Call `export` with `{"path":"lamp.glb"}` to write on the server and receive the path and byte count. Relative paths resolve from the server's working directory. Supply exactly one of `format` and `path`.

## JSON Lines

Run `feta serve` for one persistent modeling session. Send one request per line. This sequence creates a part, revises it and returns the GLB bytes.

```jsonl
{"id":1,"op":"put","args":{"part":{"name":"dome","color":"#F3AF42","shape":{"type":"ellipsoid","radii":[1,0.5,1]}}}}
{"id":2,"op":"edit","args":{"name":"dome","changes":{"shape":{"radii":[1,0.7,1]}},"ifRevision":1}}
{"id":3,"op":"inspect","args":{"name":"dome"}}
{"id":4,"op":"export","args":{"format":"glb","ifRevision":2}}
```

Check `ok` on each response. Decode `result.dataBase64` from the final response to recover the GLB in the caller. A rejected change preserves the most recent successful revision. An optional `ifRevision` rejects stale changes with a `revision_conflict` code. Edits rebuild only the affected part. A color-only edit on a part without a material reuses its geometry. GLB export serializes the cached meshes. In JSON Lines, decode `result.pngBase64` from a `preview` response to save the PNG on the client.

## Design boards, assemble parts and check fits

The `electronics`, `assembly` and `tolerance` tools accept a version 1 JSON `plan` with optional `dir` and `ifRevision`. They operate on a copy of the current scene. The session revision stays unchanged. Start with this board in an empty session.

```jsonl
{"op":"electronics","args":{"plan":{"version":1,"name":"Probe","size_mm":[25,12],"components":[{"reference":"J1","value":"Signal","footprint":"Header_1x2","at_mm":[10,6],"nets":["SIG","GND"]}]}}}
```

Without `dir`, check `pass` and `warnings`, then use `load` with the returned `scene` and `ifRevision` to make it current. Repeat for each stage of the [board example](electronics.md). Supply a new server directory in `dir` to write the scene, model, preview and tool-specific files there and receive a summary instead.

| Tool | Input plan and inline results |
| --- | --- |
| [electronics](electronics.md) | Board dimensions, footprints, holes and copper. Returns `nets`, resolved `plan`, rigid `groups` and wiring `ports`. Use the CLI for KiCad file input. |
| [assembly](assembly.md) | Directed mates, optional groups and explode offsets. Returns `steps`, `mates`, `max_residual_mm` and optional `exploded` scene. |
| [tolerance](tolerance.md) | Dimensions, fits, stacks and optional compensation. Returns measured dimensions, adjusted scene, checks and worst-case ranges. |

## Route a wiring harness

Use the `wiring` tool with a [wiring plan](wiring.md) and optional `ifRevision`. It works on a copy of the session. You can start in an empty session or mount the connectors on named parts. The plan uses millimetres and Y up.

```jsonl
{"op":"wiring","args":{"ifRevision":0,"plan":{"version":1,"name":"Lead","connectors":[{"name":"P","kind":"plug","pins":1,"at_mm":[0,0,0],"exit":[1,0,0]},{"name":"J","kind":"socket","pins":1,"at_mm":[60,0,0],"exit":[-1,0,0]}],"wires":[{"name":"W1","from":"P.1","to":"J.1","net":"Sense","awg":24}]}}}
```

Without `dir`, the response includes `scene`, `wires`, `connectors`, `nets`, `ties`, `trays`, `sleeves`, `warnings` and the current `revision`. Check `pass` and inspect the warnings. To continue editing the wired model, pass the returned scene to `load`. Supply a new server directory in `dir` to write the model, viewer, diagram and tables and receive a summary instead. For MCP, call `wiring` with the same `args` object.

## Estimate a print or prepare a plate

For an assembly that needs several beds, [`print_plates`](print-plates.md) packs the named solids at full scale and returns a ZIP with a checked 3MF per bed.

The `print` operation works on a copy of the live scene. Try these requests in a fresh JSON Lines session. For MCP, use each `op` as the tool name and pass its `args` object.

```jsonl
{"op":"put","args":{"part":{"name":"cube","shape":{"type":"box","size":[0.02,0.02,0.02]}}}}
{"op":"print","args":{"settings":{"material":"petg","copies":2},"ifRevision":1}}
{"op":"print","args":{"settings":{"material":"petg","copies":2},"dir":"plate","ifRevision":1}}
```

Without `dir`, inspect `layout`, `checks`, `estimate` and `warnings` in the response. A new server directory adds the positioned plate, settings, `report.json` and an offline geometry preview in `layers.html`. The tool returns a file list and summary. Both calls keep revision 1. See [print settings and slicing](printing.md) for profile fields. Only the local CLI invokes a slicer with `feta print slice`.

## Parametric variants and animation

Both transports can build a variant or an animated GLB or FBX from a **copy** of the current session. Neither operation edits the live scene, increments its revision or writes files. Each takes a `plan` object, optional numeric `overrides`, optional semantic `groups` and an optional `ifRevision` guard. After a history checkout, pass back its `groups` map and use its `sessionRevision` for the guard. Groups and locks apply only when supplied. The live session holds the scene alone.

Try these JSON Lines requests in a fresh `feta serve` session. For MCP, use each `op` as the tool name and its `args` as the tool arguments.

```jsonl
{"op":"put","args":{"part":{"name":"bar","shape":{"type":"box","size":[1,0.1,0.2]}}}}
{"op":"parametric","args":{"ifRevision":1,"plan":{"parameters":{"radius":1},"dimensions":[{"part":"bar","path":"/shape/size/0","value":{"$mul":[2,"$radius"]}}]},"overrides":{"radius":0.75}}}
{"op":"animate","args":{"ifRevision":1,"groups":{"shaft":{"role":"rotor","members":["bar"]}},"plan":{"name":"spin","duration":1,"fps":24,"parameters":{"angle":720},"joints":[{"id":"axle","kind":"hinge","parts":["@shaft"],"axis":[0,1,0],"pivot":[0,0,0],"limits":[0,360],"keys":[[0,0],[1,"$angle"]]}],"checks":[{"kind":"travel","joint":"axle","min":360},{"kind":"loop","max":0.0001}],"repairs":[{"angle":360}]},"repair":true}}
```

- [Parametric](parameters.md) returns the variant as `scene` and `groups`, its resolved `parameters` and the source `revision`. Here the variant is 1.5 m wide. To adopt it, call `load` with the returned `scene` and current `ifRevision`. Otherwise the next request still sees the original 1 m bar.
- [Animate](motion.md) accepts the same parameter, dimension, edit and constraint fields **inside** the motion plan. It applies them before rigging. Add `repair: true` to try declared alternatives if the first attempt fails. The example rejects a 720° turn and accepts one 360° turn. The default clip is Packed GLB. Set `"standard":true` for uncompressed GLB or `"format":"fbx"` for [animated FBX](asset-formats.md#include-motion).
- Success returns `report`, the accepted `plan` and file metadata alongside the clip. Read `result.dataBase64` in JSON Lines. In MCP, read the embedded resource as for `export` and inspect `structuredContent` for the report and plan. To replay, submit that accepted plan against the original session scene with the same groups and export profile, omitting overrides and repair.
- When no attempt passes, both transports return `motion_failed` without a clip. In JSON Lines, check `ok: false` and inspect `error.report.attempts`. In MCP, check `isError: true` and inspect `structuredContent.error.report.attempts`. Invalid requests and stale revisions return the usual error without a motion report.

## Infer mechanical assemblies

Call `understand` with `{}` to examine the current scene's Packed geometry. Supply `glbBase64` to examine a separate, self-contained static GLB. Pass the base64 file contents directly, without a data URI prefix. Neither form replaces the session or writes files. Optional `ifRevision` checks the live session revision before analysis, even with a supplied GLB.

In a fresh JSON Lines session, try two unlabelled discs.

```jsonl
{"op":"load","args":{"scene":{"version":1,"name":"demo","parts":[{"name":"one","shape":{"type":"lathe","axis":[1,0,0],"origin":[0,0.4,0],"profile":[[-0.05,0.4],[0.05,0.4]]}},{"name":"two","shape":{"type":"lathe","axis":[1,0,0],"origin":[0,0.4,1.5],"profile":[[-0.05,0.4],[0.05,0.4]]}}]}}}
{"op":"understand","args":{"ifRevision":1}}
{"op":"understand","args":{"ifRevision":1,"animate":true}}
```

- Inspect `assembly.features`, `assembly.warnings`, `plan` and `revision`. The returned confidence scores describe geometric evidence. If no assembly is recognised, `plan` is null and neither transport returns a file.
- With `animate: true`, Feta tests the inferred plan and tries any proposed repairs. On success the response also includes `report`, the accepted `plan` and the animated file, preserving the source geometry encoding. Decode `result.dataBase64` in JSON Lines. In MCP read the embedded resource and `structuredContent` as for `animate`.
- If no attempt passes, inspect `error.report` for `assembly`, `plan` and `attempts`. In MCP read this under `structuredContent`. The failed check returns no GLB. Review the source and proposed joints before retrying.
- The entire request line, including base64 expansion and framing, must fit within 8 MiB. For larger files use the [mechanics CLI](mechanics.md), for example `feta understand model.glb --analysis-only -o study`.

## Recover editable geometry

The `reverse` tool accepts `glbBase64` containing a self-contained static GLB, optional `toleranceMm` (default 0.1), `split` and `ifRevision`. It returns `scene`, `groups`, `plan`, `report` and the current `revision`. The session stays unchanged. Pass the returned scene to `load` to adopt it, then use `parametric` with the groups, plan and selected overrides. Inspect `report.parts` for available controls, retained bodies and measured gaps. Use the [reverse CLI](reverse.md) for OBJ, STL, 3MF or files too large for the 8 MiB request limit.
