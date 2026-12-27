# Model recipes

Build a whole assembly in one MCP call. Keep the recipe JSON as the source for future variants. Rerun it from the same seed so offsets and arrays never accumulate. Feta regenerates and validates each intermediate scene locally. Only the final proposal leaves the server.

Use measured surfaces to [fit one recipe parameter](recipe-calibration.md) or [solve for two to four together](joint-fit.md). Test the result against independent observations before committing.

Use [`scene_thicken`](thicken.md) to give several measured spline faces a shared wall thickness. Inspect each step’s `panels` report before committing.

## Build a cooling fin array

Call `discover_tools` with `{"query":"parametric modelling recipe"}`, then `{"name":"model_recipe"}` for the schema and a runnable example. Send the following arguments to `model_recipe` to try four fins on 8 mm centres.

```json
{
  "ifRevision": 0,
  "scene": {
    "version": 1, "name": "Cooling fins", "unit": "mm",
    "parts": [{"name":"fin","shape":{"type":"box","size":[2,20,40]}}]
  },
  "parameters": {
    "count": 4,
    "pitchMm": 8,
    "widthMm": {"$add":[2,{"$mul":["$pitchMm",{"$sub":["$count",1]}]}]}
  },
  "steps": [
    {
      "op":"scene_linear_array", "saveAs":"fins",
      "args":{"parts":["fin"],"count":"$count","step":[{"$div":["$pitchMm",1000]},0,0]}
    },
    {
      "op":"scene_material", "use":"fins",
      "args":{"material":{"metallic":0.7},"color":"#50B6B0"}
    }
  ],
  "checks": [
    {"id":"span","tool":"check_scale","args":{
      "unit":"mm","expectedSize":["$widthMm",20,40],"tolerance":0.01
    }}
  ]
}
```

The four fins span **26 mm**. Add `"overrides":{"count":6,"pitchMm":10}` to get six fins spanning **52 mm**. The material follows the new set automatically. The `parameters` result includes the derived width. A second independent check can impose a fixed maximum or a target from a drawing.

- A supplied `scene` replaces the starting geometry. Omit it to work from the current session or staged transaction candidate. An empty session can start with a [part generator](assembly-recipes.md).
- The seed follows [scene units](units.md). The [scene tools](modelling-tools.md) use metres for lengths, hence the division by 1000. The [template fitting](fit-template.md) arguments `toleranceMm` and `maxChangeMm`, [panel splitting](split-panel.md) dimensions, [extension](extend-part.md) argument `byMm`, [opening](fit-opening.md) argument `clearanceMm`, [shelf pin](fit-shelf-pins.md), [fastener](fit-fasteners.md), [keyhole](fit-keyholes.md), [linkage](fit-linkage.md) and [geared rocker](fit-geared-rocker.md) lengths, [gear pair](fit-gears.md) arguments `faceWidthMm`, `backlashMm` and `boreClearanceMm`, [dado](fit-dados.md) arguments `clearanceMm` and `minWebMm`, [pocket](fit-pockets.md) arguments `clearanceMm` and `minFloorMm` and [hole transfer](transfer-holes.md) argument `radialClearanceMm` use millimetres. The generators and checks use their own tool units.
- [Numeric expressions](parameters.md) resolve across the seed, steps and checks. Override literal numeric inputs only. Prefix a string value with `$$` to pass a literal leading `$` through this pass, including references for a nested motion plan. Keys starting with `$` are reserved for expressions.

## Name selections once

A recipe accepts 1–32 steps. Use each tool’s regular arguments without `scene` or `ifRevision`. For `scene_extract` the selected scene continues and the remainder is discarded. Nested recipes, transactions and file operations are excluded.

- On a generator, `saveAs` records the generated name, including a replacement. On a scene edit it records surviving selected parts in the supplied order followed by newly added names. A scene edit without an explicit selection saves the entire result in scene order. Use `"capture":"added"` with `saveAs` to select just the new names, for example to paint only the copies.
- `use` substitutes the saved list for `args.parts`. Supply one or the other. Selection names must be unique within a recipe. Empty captures fail. Renaming, removing or joining any member retires its selection, even when the name is reused.
- Inspect `selections` and each step’s `added`, `removed`, `partCount` and `bakedParts`. A rotated copy may become a mesh. Edit the seed or parameters and replay to change its dimensions. The exported model does not store the recipe.

## Commit with checks

A standalone call is read-only. Require `pass:true` before using the returned `scene`. Failed checks return measurements and withhold the scene. For one undoable change without transferring scene JSON, wrap the same arguments in a [transaction](guarded-edits.md). With a connected MCP client and the example above loaded as `recipe`, use the current revision on the outer request only.

```python
revision = recipe.pop("ifRevision")
request = dict(ifRevision=revision, steps=[dict(op="model_recipe", args=recipe)])
trial = call("transaction", dict(request, dryRun=True))
if trial["pass"]:
    result = call("transaction", request)
    assert result["committed"]
```

The transaction returns reports in `recipes`, keyed by each report’s zero-based `index`, without intermediate scenes. Recipe checks run immediately after their steps. Outer checks run on the final candidate. A failed check anywhere blocks the entire commit. All steps share a limit of 64 expanded edits and 16 checks including executable intents. For a malformed inner edit, inspect `error.report.index` and `error.report.recipe.index`.

## Reproduce the impeller comparison

Run the [Python example](../examples/agents/impeller.py) with a local Feta executable and fresh output directories. It connects over compact MCP, verifies discovery, mates the hub, arrays swept vanes and pins, checks a 112 × 26 × 112 mm envelope within 0.01 mm, inspects every closed solid and exports a Packed GLB.

```sh
python3 examples/agents/impeller.py feta --baseline -o manual
python3 examples/agents/impeller.py feta -o impeller
cmp manual/model.glb impeller/model.glb
python3 examples/agents/impeller.py feta --vanes 9 -o variant
```

Compare `report.json` and keep `recipe.json`. Excluding the same two discovery calls, the manual route takes nine proposal calls, one guarded load, inspection and export. The recipe takes one guarded transaction, inspection and export. `sceneRoundTripBytes` counts each proposed scene twice as compact JSON, once coming back and once resubmitted. It excludes the seed, reports, protocol framing and GLB. This measures client work. The server still builds geometry at every step.

On Linux x86-64 with the debug build, comparing the manual path on `df20e95` with the recipe gave these results. Each variant produced a byte-identical Packed GLB across the two paths.

| Vanes | Watertight parts | Calls after discovery | Repeated scene bytes | Packed GLB bytes |
| ---: | ---: | ---: | ---: | ---: |
| 12 | 20 | 12 → 3 | 2,568,242 → 0 | 34,608 |
| 9 | 17 | 12 → 3 | 1,965,110 → 0 | 31,136 |

The maximum distance between a repeated part’s volume centroid and its predicted position after rotation was under 0.000005 mm on both paths. This checks array placement in the live model. It does not measure the surface error of the curved profiles.

## Design references

[CadQuery 2.8.0 examples](https://github.com/CadQuery/cadquery/blob/v2.8.0/doc/examples.rst#L889-L977) (20 June 2026) show reusable named references. [build123d 0.15.0](https://github.com/build123d/build123d/blob/v0.15.0/src/build123d/build_common.py#L993-L1006) (18 December 2026) distinguishes new shapes from a broader selection. Feta tracks part names at step boundaries. Like [FreeCAD 26.3 transactions](https://github.com/FreeCAD/FreeCAD/blob/26.3/src/App/Document.cpp#L608-L687) (3 December 2026), a successful batch has one undo boundary.
