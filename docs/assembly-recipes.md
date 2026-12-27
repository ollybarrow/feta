# Generate and revise named parts

Use [model_recipe](model-recipes.md) when several parts share dimensions or must change together. A recipe can start from an empty session, build the geometry and check the assembly in one MCP request. Save the recipe and its inputs so the next revision can reuse the same dimensions.

Surface generators accept [XYZ measurements](spline-surfaces.md), [calibrated image observations](fit-surface-views.md) or [section drawings](section-drawings.md). For variable wall thickness, [fit both edges of filled sections](solid-sections.md) with `fit_solid_sections`. Use `replace: true` to re-fit an existing part and keep its finish.

## Try two revisions

In a fresh MCP session, ask `discover_tools` for `{"query":"generate assembly"}`, then `{"name":"model_recipe"}`. Look up each generator by name for the complete `args` schema. Send the following to `transaction` to turn a sleeve on the centre of a bored base.

```json
{
  "ifRevision": 0,
  "steps": [{"op":"model_recipe","args":{
    "parameters":{"bore":3},
    "steps":[
      {"op":"extrude_profile","args":{
        "name":"Base","distance_mm":4,
        "profile":{"type":"rectangle","size_mm":[50,30],"radius_mm":5},
        "holes":[{"type":"circle","radius_mm":"$bore"}]
      }},
      {"op":"revolve_profile","args":{
        "name":"Sleeve","axis":[0,0,1],"origin_mm":[0,0,4],
        "profile_mm":[[0,"$bore"],[0,7],[12,7],[12,"$bore"]]
      }}
    ]
  }}]
}
```

Check `committed` and use the returned revision for the next transaction. Extend the sleeve from 12 to 18 mm while keeping the base fixed. The check requires a total height along Z of 22 mm.

```json
{
  "ifRevision": 1,
  "steps": [{"op":"model_recipe","args":{
    "parameters":{"height":12,"total":{"$add":["$height",4]}},
    "overrides":{"height":18},
    "lockParts":["Base"],
    "steps":[{"op":"revolve_profile","replace":true,"args":{
      "name":"Sleeve","axis":[0,0,1],"origin_mm":[0,0,4],
      "profile_mm":[[0,3],[0,7],["$height",7],["$height",3]]
    }}],
    "checks":[{"id":"envelope","tool":"check_scale","args":{
      "unit":"mm","expectedSize":[50,30,"$total"],"tolerance":0.01
    }}]
  }}]
}
```

Expect `changedParts` to contain only `Sleeve`. Export with `{"format":"glb","ifRevision":2}` or undo the second transaction. For a read-only proposal, send the inner recipe arguments directly to `model_recipe`.

## Generator rules

- [Extrude profiles](profile-extrusion.md), [turn solids](revolve-profile.md) and [sweep tubes](sweep-tube.md) in millimetres. [Fit surfaces](spline-surfaces.md) using the generator's `unit`. Scene moves still use metres.
- A generator creates a fresh `args.name` by default. Set `replace:true` on the **step** to require an existing name and replace the whole shape in place. Supply its complete placement and dimensions. Colour and material carry over. The generator can also enable `keep_positions` for Packed export.
- Use `saveAs` to select the generated name for subsequent scene edits. A generator cannot consume `use`. A replacement adds no names, so `capture:"added"` would be empty and fails.
- List unique approved names in `lockParts`. Feta checks each against the starting scene and rejects any step that changes its shape, name or finish. Locks apply within this recipe only. An explicit `scene` sets the starting state. Omit it to protect the current assembly, and use `ifRevision` on the outer request.
- Inspect `recipes[].steps[]` for `generated`, `replaced` and `measurements`. A failed surface fit rejects the entire edit. In a transaction, `error.report.recipe.cause` carries the fitting diagnostics. A failed final check returns `committed:false`.

## Reproduce the Caldera intake revision

The [client](../examples/agents/intake.py) loads the same 99-part assembly as the [fascia example](spline-surfaces.md#try-the-vehicle-fascia). Replace the eight faceted vanes with narrower 23 mm tall curved panels. The default nose parameter adds 5 mm to a 36 mm parabolic section. Protect the other 91 parts, including the lamps and grille. Run from the repository root with Python 3.10 or newer. Only the [view scorer](../examples/agents/intake_views.py) needs Pillow.

```sh
cargo build --locked
feta="$PWD/target/debug/feta"
python3 -B examples/agents/intake.py "$feta" --baseline -o out/manual
python3 -B examples/agents/intake.py "$feta" -o out/intake
cmp out/manual/model.glb out/intake/model.glb
python3 -B examples/agents/intake_views.py "$feta" out/intake
python3 -B examples/agents/intake.py "$feta" --nose-mm 8 -o out/deeper
```

![Fixed three-quarter view of the original intake on the left and revised vanes on the right](images/intake-revision.jpg)

The [reference generator](../examples/agents/fascia/vanes.py) simulates known, paired front and top landmarks at 20 pixels/mm. Each vane uses a 5 × 5 grid. Only these rounded stations and the requested depth enter the fit. The GLB checks use unrounded points between stations on the analytic target. A separate dense reference supplies the visible mask of the four right vanes from a third camera at 32° yaw and 14° elevation. The camera stays fixed on a lamp. Intersection over union (IoU) divides the overlapping visible mask area by the area visible in either mask. Neither the mask nor the checkpoints guide the fit.

| Packed GLB | Peak distance to triangles | Outside 0.30 mm | Visible mask IoU |
| --- | ---: | ---: | ---: |
| Original intake | 2.99127 mm | 2,325 of 2,584 | 73.11% |
| Manual revision | 0.08374 mm | 0 of 2,584 | 99.79% |
| Recipe revision | 0.08374 mm | 0 of 2,584 | 99.79% |

On Linux x86-64, the manual control on [18733e9](https://github.com/ollybarrow/feta/commit/18733e9b416abf5a437cd9c0f4f686ca0fc9cb8f) took **11 modelling calls**. It loaded the seed, fitted eight surfaces separately, applied the eight parts in one transaction and exported once. The recipe took **3** for load, transaction and export. Both produced identical GLB bytes and zero drift in the six exported bounds of every protected part. This counts modelling requests only. Both paths also discover the tools, export the starting model, check the GLBs and construct the independent reference. Including all of that work, the client made **36 versus 28** MCP tool calls. See `report.json` and `views.json`.

With `--nose-mm 8`, peak error was 0.08485 mm and the two paths again produced identical model bytes. Add [`--grouped`](surface-checks.md) to check all eight vanes in one request per GLB and open the results in 3D.

The manual fits already met tolerance, so this test favoured composing generators over another silhouette correction pass. It measures distance from samples to surfaces and visible overlap at 640 × 448. It assumes known correspondences and calibration. The vanes are surface panels. This test does not establish support at the ends or manufacturing clearances. Reconstructing hidden shapes from photographs and handling noisy correspondences remain open.

## Resize a display case

[Run the second client](../examples/agents/display_case.py) to build a 160 × 82 × 23.5 mm LED case. Widen it to 188 mm, keep the four hollow posts at their original coordinates and adjust the surround, window, screen and nine bars together.

```sh
python3 -B examples/agents/display_case.py "$feta" --width 188 -o out/case
```

![LED case at 160 and 188 mm with fixed mounting centres](images/display-case.jpg)

Each directory contains the recipe, report and Packed GLB. Apply `initial/recipe.json` first, then `wider/recipe.json` against that assembly. Both sizes produced 17 watertight solids in the session. The second transaction changed 13 names. Reopening each GLB and probing the 4.4 mm bores and outer bezel at 386 locations gave a peak distance of 0.00636 mm against a 0.05 mm tolerance.

[Anthropic's 3D Builds announcement](https://claude.com/resources/articles/claude-3d-builds) (21 December 2026) shows an Opus 5.6 wall-mounted display case and a stress test. This original exercise checks dimensional editing and delivery only. It includes no structural analysis or comparison with a hosted model. [build123d 0.15.0](https://github.com/build123d/build123d/blob/v0.15.0/docs/how_to/assemblies.py#L38-L72) (18 December 2026) illustrates labelled assembly members and repeated posts. Here the four names also define the revision locks.
