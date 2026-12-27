# Feta tools for AI agents

A single Feta process keeps one editable scene. [Connect with MCP](agent-interfaces.md#connect-your-client) or launch `feta serve` for JSON Lines. Both transports use the same implementation, permissions and revision checks. All examples here use JSON Lines. In full or compact MCP mode use `op` as the tool name and pass `args` as the arguments. In [discovery mode](agent-interfaces.md#mcp), pass this pair to `call_tool` as `name` and `arguments`. Call `discover_tools`, `tool_schema` and `check_update` directly.

For a multi-step task, [plan and run a workflow](intelligence-tools.md#run-a-workflow). To pick up work across sessions, use [project memory](project-memory.md). The [CLI example](task-cli.md) combines both with a dimension check.

## Try a complete design decision

The [beam example](../examples/agents/beam.py) uses only the Python standard library and Feta. It starts a compact MCP server, creates a 200 mm cantilever, tries four depths, adopts the lightest passing beam and repeats the load check. The example saves the ranking, final analysis, editable scene, GLB and rendered PNG in a new folder.

```sh
cargo build --release --locked
python3 examples/agents/beam.py target/release/feta out/beam
```

The beam is 10 mm wide. An aluminium preset and a 10 N downward tip load stay constant. A 6 mm section deflects about 2.15 mm, above the 1 mm limit. The 8 mm section deflects about 0.91 mm and weighs 43.2 g. The 10 mm candidate passes too and weighs 54 g. This is a small-deflection beam calculation with ideal supports. See [structural assumptions](structural-tools.md) before using the results.

## Browse the catalogue offline

Generate a searchable HTML reference from your installed Feta. The [generator](../examples/agents/catalogue.py) uses Python 3.9 or later and the standard library. Each entry includes the full schema and copyable JSON Lines and MCP requests. Request templates for tools without a built-in example need your own values. The page never invokes a tool.

```sh
python3 examples/agents/catalogue.py target/release/feta tools.html
```

Choose a new file path. If you have PNG renders of example designs, pass `--thumbnails DIR` with files named after operations such as `make_hinge.png`. The generator embeds them in the HTML.

## Search by task

Describe one task at a time. The CLI, MCP and JSON Lines search the same local catalogue. They do not need a model provider, an API key or a loaded scene. Searching never runs the returned operations.

```sh
target/release/feta tools "take this speaker apart" --details
target/release/feta tools "check for collisions" --group spatial
target/release/feta tools --name detect_interference
```

Use the same requests in `feta serve` or pass each `args` object directly to `discover_tools` in MCP.

```jsonl
{"op":"discover_tools","args":{"query":"take this speaker apart","details":true,"limit":5}}
{"op":"discover_tools","args":{"query":"check for collisions","group":"spatial","limit":5}}
{"op":"discover_tools","args":{"name":"detect_interference"}}
```

1. Read **`ranked`** for the page's tool names in relevance order across groups. The speaker query returns `["plan_disassembly","exploded_view"]`. Use the first for a removal order and the second for a separated scene.
2. Read **`groups`** for each tool's category. Set `details:true` for its description, required inputs, read-only hint and `matched` terms. For example, “take this speaker apart” matches the phrase “take apart”. Use the selected tool to check whether the task is feasible.
3. Fetch the exact definition by `name`. Inspect `tool.inputSchema`, any examples and possible side effects before [calling the tool](agent-interfaces.md#mcp). Search can suggest a spelling correction. Schema lookup and execution always require exact names.

| Try this query | First tool | Why |
| --- | --- | --- |
| `cut sheet` | [`panel_cut_sheet`](panel-cut-sheet.md) | Lay out named panels and their openings on one full-size DXF. |
| `drill template` | [`drill_template`](drill-template.md) | Print verified hole centres at full size across one or more sheets. |
| `visual reasoning` | `visual_review` | Identify the part under a pixel and check what hides a required feature. |
| `align measured landmarks` | `register_landmarks` | Fit a rigid pose and check selected surfaces in the export. |
| `fit dimensions from surface measurements` | [`model_recipe`](joint-fit.md) | Fit several dimensions together while protecting approved parts. |
| `geared rocker` | [`scene_fit_geared_rocker`](fit-geared-rocker.md) | Drive a rocker from a bored gear and return one coupled cycle. |
| `shelf pins` | [`scene_fit_shelf_pins`](fit-shelf-pins.md) | Drill blind pin rows and move a shelf with its four supports. |
| `cross lap` | [`scene_fit_cross_laps`](fit-cross-laps.md) | Cut both sides of a grid of crossings or move one member and refit the matching slots. |
| `dado joints` | [`scene_fit_dados`](fit-dados.md) | Cut full-length grooves for named shelves or dividers and check the gaps. |
| `fit perspective template` | [`scene_fit_template`](fit-template.md) | Correct an angled stencil and fit editable windows and bores to a panel. |
| `split oversized panel for printing` | [`scene_split_panel`](split-panel.md) | Divide one panel into flat printable sections and measure the dovetail fit. |
| `access hatch` | [`scene_fit_hatch`](fit-hatch.md) | Fit a removable cover over a recessed module and check its extraction path. |
| `fit vents` | [`scene_fit_vents`](fit-vents.md) | Fit ventilation slots around named obstructions and check the clear area on export. |
| `fit pockets` | [`scene_fit_pockets`](fit-pockets.md) | Recess a panel for named inserts and check the remaining floor. |
| `orient curved parts` | [`print_plates`](first-layer.md) | Search tilted poses and verify first-layer sections in the 3MF. |
| `print multiple plates` | [`print_plates`](print-plates.md) | Get one checked 3MF per bed from named parts at full scale. |
| `hang on screws` | [`scene_fit_keyholes`](fit-keyholes.md) | Infer mounting slots from fixed screws and check entry, travel and overlap. |
| `fit opening` | [`scene_fit_opening`](fit-opening.md) | Cut a panel to clear a named component, including keyed outlines. |
| `plate with slots` | `extrude_profile` | Make an editable part from an outline and through cuts. |
| `fit clearance` | [`scene_fit_clearance`](fit-clearance.md) | Resolve interference while keeping approved neighbours fixed. |
| `solid sections` | [`fit_solid_sections`](solid-sections.md) | Recover both faces of a tapered solid and check sampled thickness. |
| `section drawings` | [`fit_surface_sections`](section-drawings.md) | Fit a curved part through registered profile images and check every traced column. |
| `calibrated stereo` | [`fit_surface_views`](fit-surface-views.md) | Recover a curved part from corresponding image points or isolated dot grids, including [partial views](partial-views.md). |
| `fit surface to grid` | `fit_surface` | Fit an editable spline through measured points. |
| `thicken surface` | [`scene_thicken`](thicken.md) | Turn fitted skins into editable solids and check sampled walls. |
| `verify assembly surfaces` | [`verify_surfaces`](surface-checks.md) | Check multiple named parts in one GLB request. |
| `point cloud deviation` | `measure_surface_error` | Find the worst miss on a live part or exported GLB. |
| `is this watertight?` | `inspect_geometry` | Inspect welded mesh topology. |
| `3D print this` | `print` | Estimate a job or prepare a build plate. |
| `fit four copies on the bed` | `print_bed_layout` | Calculate a layout for the copies. |
| `export a precision STEP solid` | `cad_build` | Build with Open CASCADE. |
| `export a faceted STEP file` | `export` | Export the sampled surfaces. |

Smart search uses English task phrases, word variants and keywords in names, groups and descriptions. It gives exact names priority and can correct an unambiguous single typo in a longer word. Related tools may match only part of the request. If results are empty or surprising, try shorter terms, narrow the `group` or browse with `summary:true`.

Use `--literal` or `"mode":"literal"` for the original case-insensitive substring search. All terms must match. An underscore joins words into one phrase. Literal search and browsing without a query preserve catalogue order within each group and omit `ranked`. Queries accept up to 4,096 characters.

## Discover capabilities

Run `feta tools` for current group counts. From an empty session, try the [clearance example](../examples/agents/clearance.py) with `python3 examples/agents/clearance.py target/release/feta`. It combines a diameter stack, an editable CAD test gauge and bed layout.

The [engineering example](../examples/agents/engineering.py) works from an empty session too. It diagnoses a failing beam, ranks alternative designs, selects panel stock for a vented enclosure and saves a 3MF package. See [the walkthrough](design-tools.md) for the outputs and assumptions.

| Group | Count | What to try |
| --- | ---: | --- |
| [disassembly](disassembly.md) | 2 | Plan straight removal paths, identify blockers and generate exploded views with replayable motion. |
| [design](design-tools.md) | 7 | Select engineering inputs, design a plate or enclosure, rank candidates, diagnose failures and repair within bounds. |
| [part_library](part-library.md) | 3 | Search sourced dimensions and PCB placement envelopes, import specifications and create editable CAD. |
| [vision](vision-tools.md) | 4 | [Trace pixels to parts](visual-review.md), check framing and silhouette overlap, or recover CAD from calibrated images. |
| [physics](physics-tools.md) | 4 | Solve a planar truss, thermal or fluid network, or rotary mechanism. |
| [production](production-tools.md) | 7 | [Pack print plates](print-plates.md), estimate CNC, laser, moulding and bending constraints, revise stock and prepare a ZIP package. |
| [coordination](coordination-tools.md) | 3 | Run four specialist reviews and compare reproducible benchmark results. |
| [feedback](feedback-tools.md) | 4 | Test measurements, store observations on request and propose corrections to matched designs. |

These examples run locally without saving files or calling external workers by default. Use `learn_from_feedback` with `persist:true` to save a record, or `prepare_production` with a new ZIP path to write an archive. Setting `backend:"worker"` on a team review or benchmark can share inputs with the configured worker. These four tools have no read-only hint. Check the requested arguments and client permissions before enabling them.

The following seven groups provide read-only operations. Each tool in these two tables includes a complete, runnable argument object in `tool.inputSchema.examples[0]` when requested by name.

| Group | Count | What to try |
| --- | ---: | --- |
| [components](component-tools.md) | 32 | Generate a parametric hinge or bearing and edit its parameters. |
| [profiles](profile-tools.md) | 32 | Make an extrudable structural section, cutout or gear outline. |
| [construction](construction-tools.md) | 32 | Solve intersections, tangencies, fillets or polygon offsets. |
| [modelling](modelling-tools.md) | 59 | [Fit assembly clearances](fit-clearance.md), [Fit solid sections](solid-sections.md), [Fit section drawings](section-drawings.md), [Thicken a surface](thicken.md), [Fit calibrated views](fit-surface-views.md), [fit cross laps](fit-cross-laps.md), [Fit a template](fit-template.md), [fit keyholes](fit-keyholes.md), [fit bolts and nuts](fit-fasteners.md), [recess hardware](flush-fasteners.md), [fit a crank rocker](fit-linkage.md), [fit spur gears](fit-gears.md), [fit adjustable shelves](fit-shelf-pins.md), [cut fixed joints](fit-dados.md), [recess inserts](fit-pockets.md), [fit a connector opening](fit-opening.md), [match mounting holes](transfer-holes.md), [extend a part from its seat](extend-part.md), [bend tubes](sweep-tube.md), [turn solids](revolve-profile.md), extrude profiles, fit surfaces, register assemblies or [replay recipes](model-recipes.md). |
| [mechanics](mechanical-tools.md) | 32 | Size gears, linkages, shafts and other machine elements. |
| [electrical](electrical-tools.md) | 32 | Check power, signals, PCB geometry and wire losses. |
| [print_design](print-design-tools.md) | 26 | Plan filament and resin jobs, calibrate fits and create test pieces. |

```jsonl
{"op":"discover_tools","args":{"summary":true}}
{"op":"discover_tools","args":{"group":"components","limit":5,"offset":0,"details":true}}
{"op":"discover_tools","args":{"name":"make_hinge"}}
{"op":"discover_tools","args":{"query":"clearance","details":true}}
{"op":"discover_tools","args":{"group":"cad","probe":true}}
{"op":"discover_tools","args":{"name":"solve_sketch"}}
```

The first call returns counts by group, units, capacity limits and active optional features. Omit `summary` to list names. A summary accepts filters and cannot be paged. Counts and `total` cover all matches before pagination.

Set `limit` to 1–100 and pass the returned `nextOffset` as `offset` with the same filters for another page. A CLI query defaults to five results. MCP and JSON Lines return all matches unless limited. Use `name` alone for the complete tool definition.

In compact MCP mode, `tool_schema` returns just the input schema. Nested input schemas and some enum choices are omitted from compact listings. Use full mode for clients that validate nested input locally. Set `probe` to check that the configured Python interpreter can build an Open CASCADE box. Discovery never installs packages.

| Need | Tools |
| --- | --- |
| Start and inspect a scene | `schema`, `load`, `put`, `edit`, `remove`, `inspect`, `preview` |
| [Focus on a few parts](agent-context.md) | `scene_context`, [`select_parts`](select-parts.md) |
| [Test and apply a repair](guarded-edits.md) | [`review_intent`](design-intent.md), [`change_impact`](change-impact.md), [`repair_visual`](visual-repair.md) |
| Change multiple parts safely | `transaction`, `undo`, `redo`, [`history`](model-history.md) |
| Build an [editable CAD design](cad-tools.md) in mm | `create_sketch`, `solve_sketch`, `extrude`, `revolve`, [`sweep`, `loft`](cad-loft.md), `shell`, `pattern`, `edit_feature`, `rollback`, `cad_history` |
| [Position a group from measured 3D points](landmark-registration.md) | `register_landmarks`, `load`, `measure_surface_error` |
| [Extrude a sketch with holes](profile-extrusion.md) | `extrude_profile`, `put`, `inspect_geometry` |
| [Reconstruct and verify curved panels](spline-surfaces.md) | `fit_surface`, `measure_surface_error` |
| Build precision geometry or run [bounded repairs](engineering-loop.md) | `cad_build`, `cad_rebuild`, `cad_import`, `run_engineering_loop` |
| [Understand geometry](spatial-tools.md) | `inspect_geometry`, `query_faces`, `measure_between`, `find_free_space`, `section_view`, `panel_cut_sheet`, `drill_template`, `detect_interference`, `visual_compare`, `explain_model` |
| [Analyse a beam](structural-tools.md) | `simulate_load`, `find_weak_points`, `suggest_material` |
| [Review and optimise alternatives](variant-tools.md) | `review_design`, `verify_requirements`, `compare_variants`, `optimise_design` |
| [Plan, run checks and delegate](intelligence-tools.md) | `plan_design`, `run_workflow`, `spawn_specialist` |
| [Save and resume a project](project-memory.md) | `save_project`, `list_projects`, `resume_project` |
| [Reuse a solution](intelligence-tools.md) | `remember_solution`, `retrieve_designs` |
| [Check XYZ spans and detect unit mistakes](check-scale.md) | `check_scale` |
| [Mechanics and motion](motion.md) | `reverse`, `understand`, `parametric`, `plan_motion_path`, `plan_joint_path`, `solve_motion`, `motion_envelope`, `coordinate_motion`, `review_motion`, `animate`, `simulate_motion`, `pose` |
| [Assembly and fabrication](fabrication-tools.md) | `assembly`, `electronics`, `wiring`, `component_catalog`, `import_kicad`, `tolerance`, `validate_tolerances`, `print`, `inspect_print`, `manufacture` |
| [Inspect a deliverable](exports.md) and export it | `project`, `draw`, `render`, `audit`, `simplify`, `optimize`, `lod`, `export`, `batch` |
| Manage capabilities | `discover_tools`, `check_update`, `local_workflow` |

## Make a reversible change

Keep the connection open. The example assumes an empty scene at revision zero. Get the current revision from `inspect` before working on an existing scene.

```jsonl
{"op":"transaction","args":{"ifRevision":0,"preview":true,"steps":[{"op":"put","args":{"part":{"name":"base","shape":{"type":"box","size":[0.12,0.01,0.06]}}}},{"op":"put","args":{"part":{"name":"cap","shape":{"type":"box","size":[0.04,0.01,0.03],"center":[0,0.02,0]}}}}]}}
{"op":"measure_between","args":{"a":"base","b":"cap","ifRevision":1}}
{"op":"undo","args":{"ifRevision":1}}
{"op":"redo","args":{"ifRevision":2}}
```

A transaction stages 1–64 scene edits on a private copy and commits one revision if all supplied checks pass. For [guarded editing](guarded-edits.md), provide `checks` or `intents` and test with `dryRun:true`. Check both `pass` and `committed`. An error identifies the failing step by zero-based index. Steps accept `put`, `edit`, `remove`, `load` and [`model_recipe`](model-recipes.md). Each edit inside a recipe counts toward the limit. File writes, workers and nested transactions cannot be rolled back. Use `batch` for multi-format exports. When `preview` is true, the transaction must also render successfully to commit.

Undo and redo each create a new session revision. A new edit clears redo. Recent scene snapshots are held in memory, bounded to 32 snapshots and 32 MiB in each direction. A snapshot exceeding that budget drops the corresponding stack. Use `history` for durable versions. Undo restores the scene after a history checkout but leaves persistent branches, saved files and memories untouched. For stale inputs, refresh with `inspect` and review the change before retrying.

## Keep evidence separate from edits

- Use Y up. [Native scene input](units.md) accepts m (default), mm, cm and in. Feta stores metres. CAD designs and fabrication dimensions use millimetres. Check the declared units on each result.
- CAD calls pass an explicit `design`. Keep that document with formulas and constraints. Use `load` on the returned `scene` to adopt tessellated geometry. `rollback` truncates a copy of a CAD history. `undo` works on session edits.
- [`coordinate_motion`](motion-coordination.md) synchronizes two to four rigid payloads on fixed paths with optional [coordinated turns](motion-rotors.md). Set [speed and acceleration limits](motion-ramps.md) to calculate durations and inspect planned peaks in `schedule.payloads[].profile.legs`. Inspect `schedule` for waits and swept conflicts. Send `motion` to `simulate_motion` before baking. The `baseline` may collide.
- To [limit joint speed and acceleration](joint-timing.md), send `timing.limits` keyed by joint ID to `plan_joint_path`. Use `timing.mode: "stretch"` to allow delays. Read `scheduledTime` on each stop and check `report.timing.joints` for peaks.
- For [Cartesian goals](cartesian-goals.md), pass `goals` to `plan_joint_path`. The [Relay example](../examples/agents/relay.py) starts with zero-valued keys, solves six tool poses and checks the routed animation on the same revision.
- [`plan_joint_path`](joint-paths.md) finds detours between timed hinge and slider poses. The [barrier example](../examples/agents/barrier.py) checks the original collision and replays the solution on the same revision.
- [`solve_motion`](inverse-kinematics.md) tracks a point through timed world positions. Supply `orientations` and `angleTolerance` to [control rotation](inverse-kinematics.md#control-orientation) as well. Check `report.pass` before replaying `motion` with `simulate_motion` at the same revision. The [inspection example](../examples/agents/inspection.py) verifies a path under a gauge.
- [`motion_envelope`](motion-envelope.md) reserves space over the whole clip. Supply a literal `plan`, a grid `cell` in metres and optional `parts` and `margin`. The [probe example](../examples/agents/envelope.py) uses the returned `scene` to plan a second move.
- [`review_motion`](motion-review.md) returns sampled surface gaps, closest points and violation ranges for a literal hinge and slider plan. Increase `substeps` to check between frames. Use `simulate_motion` at the same revision for the full set of export checks.
- [`plan_motion_path`](motion-paths.md) moves a selection through XYZ offsets around stationary obstacles. Add [`request.turn`](motion-turns.md) to allow in-place rotation or require specific orientations. Keep the revision fixed and pass the returned `motion` as `plan` to `simulate_motion` or `animate` for sampled mesh checks.
- `simulate_motion` shares the [animation plan](motion.md) with `animate`. It omits the clip by default. Set `includeModel` for a passing GLB or FBX. `validate_tolerances` takes the same plan as [`tolerance`](tolerance.md) and returns only the report. Inspect `pass`, measurements and warnings even when a tool call succeeds.
- `optimise_design` compares native geometry on a bounded grid. `optimize` cleans and compresses a static GLB. A winning design only becomes the live scene after an explicit `load`.
- Scene operations are local. Built-in specialists use independent copies. [External workers and saved solutions](intelligence-tools.md) have separate controls. Keep secrets out of task text and memory.
- For [error recovery](error-recovery.md) inspect `error.code`, `error.message` and any `error.report`. MCP returns images and file resources in `content`. JSON Lines returns `pngBase64` or `dataBase64`. Stay below the 8 MiB input limit, including JSON and base64 overhead.

## Inspect and deliver geometry

```jsonl
{"op":"project","args":{"plan":{"part":"base","right":[1,0,0],"up":[0,1,0],"points":[[0,0],[0.02,0]]}}}
{"op":"draw","args":{"view":"top","format":"pdf"}}
{"op":"render","args":{"size":[1280,720],"samples":8,"background":"transparent","camera":{"toward_camera":[0.5,0.8,1]}}}
{"op":"simplify","args":{"chordMm":0.1,"keep":["base"]}}
{"op":"optimize","args":{"meshopt":true,"keepPositions":["base"]}}
{"op":"lod","args":{"dir":"levels","triangles":10000,"bytes":50000,"levels":1}}
```

`render`, `audit` and `optimize` also accept `glbBase64`. Use a static core GLB for optimisation. Set `size` to `[3840,2160]` for 4K studio output. Use `pose` with an animated `glbBase64` and `time` in seconds to obtain a static GLB. A [measurement plan](../src/audit/mod.rs) can be supplied to `audit` as `plan`, or to `lod` as `audit` to check every level.

## Local CLI workflows

The separate `local_workflow` tool is for trusted clients that share a filesystem with Feta. It can run operator-selected Feta subcommands with the server's file and process permissions. This includes jobs that can launch external agents, use paid services or invoke a local slicer. Only enable commands appropriate for the client. By default the list is empty. The in-memory tools above work independently.

For example, start a server with `FETA_LOCAL_WORKFLOWS=wiring,ideas feta serve`. The client can inspect the permitted names with `discover_tools`. Supply a command name and an array of literal arguments.

```jsonl
{"op":"local_workflow","args":{"command":"wiring","arguments":["catalog"]}}
{"op":"local_workflow","args":{"command":"ideas","arguments":["--help"]}}
```

Each call starts the same Feta binary in a separate process. It works with files instead of the live session. The tool accepts no shell, executable overrides or nested server command. It limits output to 8 MiB per stream and waits up to one hour. Errors or timeouts can leave files on disk. Check the destination before retrying. Running a slicer does not send a job to a printer.
