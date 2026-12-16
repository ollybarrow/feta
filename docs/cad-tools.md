# CAD tools for agents

Use the same tools through [MCP or JSON Lines](agent-interfaces.md). Start with `discover_tools` and `{"group":"cad","details":true,"probe":true}` to see available operations and check the configured [Open CASCADE installation](cad.md#install-the-optional-cad-kernel). Use `{"name":"create_sketch"}` to inspect a single input schema.

**Keep the editable `design` returned by each modelling tool.** Pass it back with the next call. Each design carries its complete [feature history](parametric-cad.md), including formulas, original sketch guesses and constraints. Retain an earlier design to branch or undo an edit. CAD operations leave the native scene and its revision unchanged. To adopt the returned `scene`, call `load` with `ifRevision` set to the revision in the reply.

CAD lengths are in millimetres. Native Feta scenes and motion checks use metres. Angles in features use degrees.

## A first design

Send these JSON Lines to `feta serve` or use each `op` as an MCP tool name and `args` as its arguments. The second line includes the first result’s design.

```jsonl
{"op":"create_sketch","args":{"name":"Spacer","parameters":{"radius":8},"feature":{"id":"ring","profile":{"type":"circle","radius_mm":"$radius"},"holes":[{"type":"circle","radius_mm":3}]}}}
{"op":"extrude","args":{"design":{"version":1,"name":"Spacer","units":"mm","parameters":{"radius":8},"features":[{"id":"ring","op":"sketch","profile":{"type":"circle","radius_mm":"$radius"},"holes":[{"type":"circle","radius_mm":3}]}]},"feature":{"id":"pad","sketch":"ring","distance_mm":4}}}
```

The second result selects the `pad` body. Call `edit_feature` with its design and `"overrides":{"radius":10}` to widen the spacer while keeping the bore diameter at 6 mm. Call `cad_build` with the resulting design and `"format":"step"` to obtain the solid.

## Offline sketch and history tools

These operations run without Open CASCADE. They validate the history, feature inputs and dimensions. A successful solid build is still needed to establish geometric feasibility.

| Tool | Arguments and results |
| --- | --- |
| `create_sketch` | Supply a `feature` with `id` and `profile`. Include `name` and `parameters` for a new design, or pass a `design` to append a sketch. Use `points_mm` and `constraints` for [geometric solving](parametric-cad.md#solve-a-sketch). |
| `solve_sketch` | Supply a `design`, optionally a sketch `id` and numeric `overrides`. Inspect `sketches[].resolved` and, for named points, `sketches[].solver`. Errors include residuals in `error.report` for conflicting or incomplete strict sketches. |
| `extrude` | Supply the `design` and a `feature` such as `{"id":"pad","sketch":"ring","distance_mm":4}`. |
| `revolve` | Use `{"id":"rim","sketch":"section","axis":"v","angle_deg":360}`. Reference a profile on one side of the axis. |
| `sweep` | Use `{"id":"pipe","sketch":"ring","path_mm":[[0,0,0],[0,0,25],[40,0,25]],"bend_radius_mm":10}`. The first segment must be normal to the sketch. See [sweep and loft](cad-loft.md). |
| `loft` | Use `{"id":"adapter","sketches":["lower","upper"],"ruled":false}` for ordered sections on parallel planes. |
| `shell` | Use `{"id":"cup","target":"pad","thickness_mm":1,"opening":"+z"}` to append a hollow feature. Omit `opening` for a closed cavity. |
| `pattern` | Include the operation in the feature. Use `{"id":"row","op":"linear_pattern","target":"pad","count":3,"step_mm":[24,0,0]}` or `{"id":"bolt_circle","op":"circular_pattern","target":"pin","count":6,"axis":"z"}`. |
| `edit_feature` | Supply the `design` and at least one of `edits`, `overrides`, `suppress` or `enable`. Use an array of [edit operations](parametric-cad.md#modify-the-history) for `edits`. Include the feature’s `op` in each insert or replacement. Supply ID arrays for `suppress` and `enable`. The whole edit must validate. |
| `rollback` | Supply a `design` and a body ID in `through` to return an editable prefix ending with that body. |
| `cad_history` | Supply a `design` and optional numeric `overrides` to inspect resolved feature inputs, parameter dependencies and outputs. Keep the editable design for further changes. |

Appending a body feature returns the new `design`, resolved `feature` and selected `outputs`. An explicit `outputs` list in the source is preserved unless you pass replacement body IDs. Without an explicit list the last available body is selected. Reuse IDs for references and choose a distinct ID for every new feature.

## Precision exchange and engineering checks

| Tool | Arguments and results |
| --- | --- |
| `cad_build` | Supply a `design` and optional numeric `overrides`, or omit the design to build the current native scene with an optional [operations plan](cad.md#operations). Choose `format` of `step` or `iges`. Defaults to STEP or the extension of a supplied new server `path`. |
| `cad_import` | Supply `format` and a self-contained STEP or IGES file in `dataBase64` to obtain a sampled `scene`. |
| `cad_rebuild` | Supply a `design` and optional numeric `overrides` to verify STEP exchange and obtain the updated `design`, `scene`, `parts` measurements and `outputs`. |
| `run_engineering_loop` | Supply a `design` and [engineering plan](engineering-loop.md) as `plan`. Use the [slide](../examples/cad/solved-slide.json) and [repair plan](../examples/cad/slide-repair.json) to test a 2 mm clearance requirement. A passing inline result contains `design`, `scene` and the attempt log in `report`. Exhausting the search returns `error.report` with diagnostics and no geometry. |

`cad_import` and `cad_rebuild` accept `toleranceMm` for tessellation. The default is 0.1 mm. For the engineering loop, set `tolerance_mm` inside `plan`. Motion and manufacturing checks are sampled. Review the [limitations](engineering-loop.md#motion-simulation) before drawing conclusions.

For `cad_rebuild` and `run_engineering_loop`, choose one of the following output modes.

- Omit both `dir` and `artifact` for an inline JSON response.
- Set `artifact` to `model.step`, `model.glb` or `preview.png` for an additional file. With a verified motion plan, the loop also accepts `motion.glb`.
- Set `dir` to a new server directory for a complete bundle and compact summary. An exhausted loop writes only `report.json`.

MCP returns inline files as resources with the base64 bytes in `resource.blob`. JSON Lines returns `dataBase64`. Inline binary outputs are limited to just under 6 MiB for reuse in an 8 MiB request. Use a new server path or directory for larger exports. For a large import, use the [CAD CLI](cad-import.md).
