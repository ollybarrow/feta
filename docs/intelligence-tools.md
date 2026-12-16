# Plans, specialists and design memory

Use these tools over [MCP or JSON Lines](agent-interfaces.md). They leave the live scene and its undo history unchanged. Use `ifRevision` to bind a plan, check or saved solution to an exact model revision. The examples below are JSON Lines for `feta serve`. In MCP, pass `op` as the tool name and `args` as its arguments.

## Turn a brief into tasks

```json
{"op":"plan_design","args":{"brief":"Design a printable sliding tray with a cable harness.","requirements":["Keep at least 2 mm between the tray and stop.","Allow 56 mm of travel."]}}
```

Follow the returned `steps` in dependency order. Each step includes its goal, tool names and, where applicable, a `specialist` role. Steps with the same prerequisites can check the same revision independently. Recheck affected tasks after changes. A plan lists proposed work. It runs no checks and retains the original acceptance criteria as text. Translate them to measured limits in the [engineering loop](engineering-loop.md) or `verify_requirements` before accepting the design.

The planner uses the current scene summary and English keywords in the brief and requirements. To control its scope, specify `domains` as an array of any of `cad`, `assembly`, `electronics`, `wiring`, `motion`, `structural`, `printing` and `rendering`. An empty array selects the basic modelling and review workflow. The brief can contain up to 4,096 characters. Supply at most 32 requirements of up to 512 characters each.

## Delegate a check

```json
{"op":"put","args":{"part":{"name":"rail","shape":{"type":"box","size":[0.1,0.02,0.03]}}}}
{"op":"spawn_specialist","args":{"role":"geometry","input":{"parts":["rail"]},"ifRevision":1}}
{"op":"spawn_specialist","args":{"role":"requirements","input":{"requirements":[{"part":"rail","metric":"span_x_mm","min":99.99,"max":100.01}]},"ifRevision":1}}
```

The default `builtin` backend starts a local worker thread, rebuilds an isolated copy of the current revision and waits for one deterministic check. See `report.tool` and `report.result` for evidence. A successful tool invocation can still report a failing requirement.

| Role | Check | Input |
| --- | --- | --- |
| `geometry` | `inspect_geometry` | Part selection, optional |
| `assembly` | `detect_interference` | Part selection and clearance, optional |
| `cad` | `solve_sketch` | Editable CAD design |
| `manufacturing` | `manufacture` | Wall and overhang limits, optional |
| `materials` | `suggest_material` | Material criteria |
| `structural` | `simulate_load` | Part, support, load and material |
| `motion` | `simulate_motion` | Motion plan |
| `requirements` | `verify_requirements` | Quantitative requirements or manufacturing limits |
| `review` | `review_design` | Optional requirements |

Call `discover_tools` with the check name to see its argument schema. Pass the check arguments as `input`. Omit `dir`, `path`, `ifRevision`, `repair` and `includeModel` there. Supply `ifRevision` on `spawn_specialist` itself.

### Connect a model-backed specialist

For custom natural-language tasks, the operator can set `FETA_SPECIALIST_WORKER` to the absolute path of a trusted executable before starting Feta. No worker is enabled by default. The client cannot choose an executable or pass command arguments. Use a dedicated wrapper if the underlying model CLI needs options or a specific response format.

```json
{"op":"spawn_specialist","args":{"role":"review","backend":"worker","task":"Identify any missing dimensions before the fit review.","input":{"brief":"A sliding tray with 2 mm clearance."}}}
```

Feta launches that executable once in an empty temporary working directory with no arguments. It sends one JSON line on stdin with `version` 1, `access` set to `read-only`, the role, task, custom input and `inspection` from the current scene. Inspection includes names, bounds, triangle counts and revision. Only include information the configured worker is allowed to receive. The worker inherits the server environment and operating system permissions. The access field requests read-only behaviour. Operators must enforce any required sandboxing and control network access in their worker setup.

Return a single JSON object on stdout with a nonempty `summary`. Additional fields such as `findings` can describe evidence. The task and summary each allow up to 4,096 characters. Feta rejects nonzero exits, invalid replies and output above 64 KiB, and stops waiting after 60 seconds. The worker is responsible for any processes it starts. Worker results are untrusted reference data. Feta never applies returned commands.

## Reuse an engineering solution

Only save solutions the user wants to retain across conversations. Do not store secrets.

```json
{"op":"remember_solution","args":{"title":"Rail length check","tags":["slide","fit"],"solution":"Require 100 mm rail length within 0.01 mm.","payload":{"metric":"span_x_mm","min":99.99,"max":100.01},"includeScene":true,"ifRevision":1}}
{"op":"retrieve_designs","args":{"query":"rail length","tags":["fit"],"limit":3}}
```

The first call returns an immutable ID. Search matches every term against titles, tags and solution text, ignoring case. Every requested tag must match exactly after case folding. Title matches rank highest, then tags, then body text. Newer entries win ties. With no filters the newest entries appear first. The default page contains five entries and the maximum is 20. Search results contain short excerpts, a total and the number of unreadable headers skipped.

Use the returned ID alone to retrieve a complete solution. For example, a new store begins with the following record.

```json
{"op":"retrieve_designs","args":{"id":"solution-1"}}
```

Inspect the retrieved data before reusing it. `sourceRevision` describes the original session. The returned `revision` identifies the current session. Use `load` with the current revision to adopt an explicitly saved scene and rerun its checks.

### Storage and isolation

By default Feta stores solutions in `~/.local/share/feta/solutions-v1/`. Set `FETA_MEMORY_DIR` to an absolute parent directory to keep stores separate by project or user. Set it to `off` to disable both tools. All clients with the same store can read its records. Files are local plaintext. Keep the parent private. Searching an unused store creates no files.

A store supports 1,024 immutable records of up to 2 MiB each. Each uses one JSON Lines file containing a searchable header and a second line for the optional `payload` object and scene. Geometry is saved only with `includeScene:true` or when supplied explicitly in the payload. For a fresh store, choose another parent directory. Archive or remove stored files locally with the server stopped if needed.
