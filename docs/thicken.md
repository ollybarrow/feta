# Give a measured surface a wall

“Give this visor a 2 mm wall above its measured face. Keep the case and LEDs fixed.”

An agent can preserve a fitted face, add material on the free side and check the new wall in one recipe step. Start with a named `spline_surface` fitted from [calibrated views](fit-surface-views.md) or [XYZ stations](spline-surfaces.md). Keep the original grid and independent check points.

## Try a curved visor

Search `discover_tools` for `thicken surface`. Call `scene_thicken` with these arguments for a read-only proposal.

```json
{
  "scene": {
    "version": 1, "name": "Canopy", "unit": "mm",
    "parts": [{
      "name": "Visor",
      "shape": {
        "type": "spline_surface", "tolerance": 0.05,
        "grid": [[[0,0,0],[40,0,8],[80,0,0]],[[0,25,0],[40,25,8],[80,25,0]]]
      }
    }]
  },
  "parts": ["Visor"], "thicknessMm": 2, "minWallMm": 1.8
}
```

Omit `scene` to work from the current assembly. Select 1–32 distinct parts by exact name, with at most 100,000 output triangles in total. Supply a positive nominal `thicknessMm`. The sampled lower limit `minWallMm` defaults to 90% of nominal and must be positive and no larger than nominal. Both are in millimetres regardless of input units.

The original face stays in place. Material extends opposite its surface normals. To put material on the other side, set `reverse:true` once. This toggles the reference winding. To revise a `spline_panel`, omit `reverse` and give the new absolute thickness. Each revision starts at the same grid. The stored shape has a nested `surface` (the original spline fields without `type`) and a `thickness` in scene or part units, normalised to metres on load. Uniform scales and mirrors keep it editable. Unequal scaling bakes the result to a mesh.

Existing surface scenes keep their original format. Readers of the new shape must understand `spline_panel`. Rust clients matching every `Shape` variant need an arm for `Shape::SplinePanel { surface, thickness }`. Use a Standard GLB to share the geometry with older viewers.

## Commit and verify

1. Bind the request to the selected part, picked point, scene digest and revision. Use `scene_thicken` as a [model recipe](model-recipes.md) step. Protect other parts with `lockParts`. Preview the recipe in a `transaction` with `dryRun:true` and the original `ifRevision`.
2. Review `changedParts`, `bakedParts` and `recipes[0].steps[0].panels`. A standalone call returns `panels` alongside the proposed `scene`. Each entry gives triangle counts and separate `native` and `packed` checks including `samples`, `opposingHits` and `minWallMm`. Commit the same transaction without `dryRun` and confirm the revision and results.
3. Recheck the whole GLB against the independent points. Check contact with other parts separately. Use `scene_extract` and an isolated session for the selected solids. Run [manufacture](manufacturing.md) in the intended orientation and inspect overhangs and supports before printing. Export [3MF](printing-formats.md) for the solids and retain the editable scene.

The tool pairs each tessellated vertex with a point along its normal and closes all four edges. It rejects local folds, checks contact between triangles sharing no vertex position and fails on exhausted search budgets. It requires one closed outward shell and checks that the reopened Packed GLB preserves the oriented triangles. The spline tolerance controls the reference face. A sampled wall can be thinner than the vertex offset, especially on a bend. These checks cannot guarantee a continuous minimum or exclude all self-contact. Recheck after other edits or direct scene loads, which bypass the tool's export and wall checks.

## Repeat the two assembly checks

The [Claude 3D Builds article](https://claude.com/resources/articles/claude-3d-builds) shows a wall-mounted LED display. [Claude's guide](https://support.claude.com/en/articles/19151300-get-started-with-claude-3d-builds) describes targeted changes and 3MF downloads. This test uses original synthetic surveys of a display and a vehicle intake. The control is Feta [ada3fd6](https://github.com/ollybarrow/feta/commit/ada3fd6a5d520dbf300525aaafbd5537287c7b34).

The [headless MCP client](../examples/agents/thicken.py) replays two fixed interpretations of the plain-language requests. The control screens the same fitted skins with generic repair. Use fresh output directories and Python with Pillow for the image checks.

```sh
python3 -B examples/agents/fit_surface_views.py target/debug/feta -o out/skins
python3 -B examples/agents/thicken.py target/debug/feta out/skins --control -o out/open
python3 -B examples/agents/thicken.py target/debug/feta out/skins -o out/panels
python3 -B examples/agents/intake_views.py target/debug/feta out/panels/caldera
```

| Assembly | 3MF boundary edges before → after | Closed solids | Nominal / thinnest sampled | Peak GLB error before → after | Fixed parts |
| --- | ---: | ---: | ---: | ---: | ---: |
| Lumen visor | 56 → 0 | 0 → 1 | 2 / 1.995 mm | 0.138 → 0.138 mm | 17 |
| Caldera vanes | 768 → 0 | 0 → 8 | 1.2 / 1.172 mm | 0.090 → 0.090 mm | 91 |

The [3MF check](../examples/agents/thicken_checks.py) reads the exported indices and checks [edge pairing and orientation](https://github.com/3MFConsortium/spec_core/blob/997b385e06f3181cf9aae0c578e0b45ccd48ccb2/3MF%20Core%20Specification.md#L573-L588), connected vertex fans, volume, reference faces and paired offsets. All 4,709 original vertices remained. Peak offset error was under 0.000017 mm. All 2,907 withheld points passed at 0.30 mm with zero locked-part drift. Added material changed the oblique intake silhouette overlap with the open reference from 0.9980 to 0.9923. A 3 mm inward offset folded at the vane nose and was rejected.

The exports retain assembly coordinates. Four outer vanes touch their ducts, the visor is about 0.009 mm from the bezel and both designs have overhangs. `print_plates` found no flat bed contact for the visor or the first right vane on a 340 × 320 × 200 mm bed. Mounting, practical clearances, print orientation and physical fit remain open.
