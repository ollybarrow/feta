# Plans, specialists and design memory

Use these tools over [MCP or JSON Lines](agent-interfaces.md). They leave the live scene and its undo history unchanged. Use `ifRevision` to bind a plan, check or saved solution to an exact model revision. The examples below are JSON Lines for `feta serve`. In MCP, pass `op` as the tool name and `args` as its arguments.

## Turn a brief into tasks

```json
{"op":"plan_design","args":{"brief":"Design a printable sliding tray with a cable harness.","requirements":["Keep at least 2 mm between the tray and stop.","Allow 56 mm of travel."]}}
```

Use the top-level `steps` for the full job, including authoring and delivery. Each includes a goal, suggested tools and an optional specialist role. The separate `workflow.steps` are the operations Feta can run locally. Planning alone leaves the model untouched.

The planner uses the current scene summary and English keywords in the brief and requirements. To set the scope yourself, pass a `domains` array using the names below. An empty array selects the basic geometry, scale and review steps. The brief can contain up to 4,096 characters. Supply at most 32 text requirements of up to 512 characters each.

## Run a workflow

1. Read the generated `workflow` and `missingInputs`. Load or create the model if needed. A standalone board or harness can generate geometry from an empty session.
2. Pass `workflow` to `run_workflow`. Use `inputs` on either operation to supply a map of step IDs to tool arguments. Runtime values replace individual top-level arguments, including whole arrays or nested plans. Inspect each tool schema with `discover_tools`.
3. Inspect `status` and each step's `result` or `error`. For `needs_input`, supply the missing fields and rerun. A failed check sets `failed` even if the transport returned success. Affected steps are `blocked` with a `blockedBy` list. Independent checks can still finish.
4. On `completed`, review any returned `scene` before adopting it with `load`. Preview and export separately. Recheck all `manualReview` items. Completion covers the structured checks only. Text in the brief or requirements never supplies numerical limits.

For example, call `plan_design` on a loaded plate with these arguments. The [CLI walkthrough](task-cli.md) includes the model and [project handoff](project-memory.md).

```json
{
  "brief": "Check this printable plate",
  "inputs": {
    "scale": {"unit":"mm", "expectedSize":[100,10,60], "tolerance":0.05},
    "printing": {"wallMm":1.2},
    "review": {"requirements":[{"metric":"span_y_mm","min":9.95,"max":10.05}]}
  }
}
```

Use the returned object as `run_workflow` arguments by selecting its `workflow` field. For example, in a client with a function `call(name, args)` that returns the result object, repeat the screen with a stricter wall threshold.

```python
plan = call("plan_design", options)
report = call("run_workflow", {
    "workflow": plan["workflow"],
    "inputs": {"printing": {"wallMm": 1.6}},
    "ifRevision": plan["revision"],
})
```

Use the current session's revision after restoring a project. The workflow is portable and holds no lock on a particular scene.

### Operations and prerequisites

| Step ID | Executed tool | What to supply or review |
| --- | --- | --- |
| `cad` | `solve_sketch` | Provide `design`. Rebuild and load matching geometry separately. Check remaining degrees of freedom. |
| `electronics` | `electronics` | Board `plan` |
| `mates` | `assembly` | Constraint `plan` with an existing model |
| `wiring` | `wiring` | Harness `plan` with host parts loaded when needed |
| `geometry` (always) | `inspect_geometry` | Mesh measurements and topology |
| `scale` (always) | [`check_scale`](check-scale.md) | Use `expectedSize` for a pass or fail verdict. Otherwise this step only measures. |
| `assembly` | `detect_interference` | Requires closed parts and zero contacts within the chosen clearance. Scope `parts` carefully around intentional joints. |
| `tolerances` | `validate_tolerances` | Tolerance `plan` |
| `motion` | `simulate_motion` | Motion `plan` and optional groups |
| `structural` | `simulate_load` | Part, axes, material, supports and loads |
| `printing` | `manufacture` | Optional wall and overhang thresholds |
| `disassembly` | `plan_disassembly` | Optional anchor and removal constraints |
| `rendering` | `inspect_views` | Framing and visibility checks. Use `preview` for the final image. |
| `visual` | [`visual_review`](visual-review.md) | Select a single view and `requiredParts`. Optionally supply a point, region, contrast threshold or aligned reference. Workflow reports contain measurements only. |
| `review` (always) | `verify_requirements` | Set numeric [requirements](variant-tools.md). The default only confirms the model has at least one part. |

The optional steps above are also the domain names. Feta runs the selected preparation steps through `wiring` in order. Each successful board, mate or wiring operation updates an isolated copy for subsequent checks. The independent checks depend on `scale`, and `review` waits for all of them.

Only the built-in graph for the selected domains can run. Use `plan_design` again to change scope. The runner rejects edited dependencies, arbitrary tool names, nested revision guards, output paths, replacement scenes and repair or image switches. It cannot invoke workers or [local CLI workflows](agent-toolkit.md#local-cli-workflows). No generated scene is returned on failure or missing inputs.

### Run the Beacon board example

From the repository root, use `jq` to bind the four existing [Beacon](electronics.md) plans to the steps that need them. The runner passes the board to the mate solver and routes wires on the mounted assembly. It then checks the PCB size and the tolerance plan on the combined model.

```sh
out=$(mktemp -d)
E=examples/electronics
jq -n --slurpfile board "$E/board.json" --slurpfile mates "$E/assembly.json" \
  --slurpfile wires "$E/wiring.json" --slurpfile fit "$E/tolerance.json" '
  {electronics:{plan:$board[0]}, mates:{plan:$mates[0]},
   wiring:{plan:$wires[0]}, tolerances:{plan:$fit[0]},
   scale:{part:"PCB",unit:"mm",expectedSize:[64,1.6,38],tolerance:0.01}}' > "$out/inputs.json"
target/release/feta plan "Check PCB mates, wiring and tolerances" --scene "$E/base.json" > "$out/plan.json"
target/release/feta workflow "$out/plan.json" --scene "$E/base.json" --inputs "$out/inputs.json" > "$out/report.json"
jq '.status, [.steps[] | {id,status}]' "$out/report.json"
jq -e 'select(.status == "completed") | .scene' "$out/report.json" > "$out/scene.json"
```

Use the [individual tools](../README.md#mount-and-wire-a-circuit-board) when you need the board viewer, a cut list or other production files.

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
