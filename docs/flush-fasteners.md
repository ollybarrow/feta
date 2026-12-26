# Recess bolts and hex nuts

> Recess the heads in this panel and trap the hex nuts in the Back. Keep the hardware at least 0.25 mm inside both faces, with 0.2 mm side clearance and 1.2 mm of material under each seat. Use the shortest stocked M4 bolts with at least 1 mm past the nuts. Leave everything else fixed.

On the Beacon display, a 40 mm bolt projects 9 mm beyond the back and the head stands 4 mm above the front. One recipe step refits all four joints with 25 mm bolts. The heads finish 0.60 mm inside the bezel and the tips finish 1.40 mm inside the back.

## Agent workflow

Bind the picked bezel to the current scene and revision. Discover `flush fasteners` over [MCP](agent-interfaces.md#mcp) and inspect `scene_fit_fasteners`. Use the original drilled profiles. Identify the mating panel and get the actual head, nut and stock dimensions. Lock all parts except the two panels and the hardware being replaced.

This [recipe](model-recipes.md) step replaces the installed M4 set and keeps its finishes. Omit `replace` for new hardware. Omit `recess` for the [surface fit](fit-fasteners.md) that preserves the profiles.

```json
{
  "op": "scene_fit_fasteners",
  "args": {
    "parts": ["Bezel", "Back"], "prefix": "M4", "replace": true,
    "diameterMm": 4, "headDiameterMm": 7, "headHeightMm": 4,
    "nutAcrossFlatsMm": 7, "nutHeightMm": 3.2,
    "stockLengthsMm": [8, 10, 12, 16, 20, 25, 30, 35, 40],
    "minProtrusionMm": 1, "minClearanceMm": 0.15,
    "recess": {"setbackMm": 0.25, "minFloorMm": 1.2, "clearanceMm": 0.2}
  }
}
```

Preview the recipe with `transaction`, `ifRevision` and `dryRun`. Check the changed names and `fasteners.recess` before committing at the same revision. The two panels become indexed meshes listed in `bakedParts`. Keep the seed scene and recipe to change stock, panel thickness or holes later. The bolts and nuts remain separate native parts.

## How the fit works

Feta matches up to 16 pairs of circular bores on parallel extrusions in head-side order. The agent supplies no axis or pocket locations. The first panel gets round, flat-bottomed counterbores and the second gets hexagonal nut pockets.

- `setbackMm` applies to the top of the head and the bolt tip. The nut sits farther in by at least the requested projection.
- `minFloorMm` protects the remaining panel thickness under each bearing face. The original through bore continues through this floor.
- `clearanceMm` is a per-side gap at the head and nut flats. The opening includes a 0.002 mm allowance per side for float rounding. Hex flats must still block rotation past the nut corners. The separate `minClearanceMm` controls the shank.

For each stock length in ascending order, the combined depth is the outside span minus the under-head length plus nut thickness and required projection. Feta checks both setback and floor limits, then splits that depth to maximise the thinner floor. In the display the span is 31 mm, including 18 mm of spacers. The 25 mm bolt needs 10.2 mm of combined depth. Cutting 4.6 mm into the 6 mm bezel and 5.6 mm into the 7 mm back leaves 1.4 mm under each seat.

Feta checks the nominal fit against native meshes and a reopened Packed GLB. Both panels must remain closed single solids. Each joint reports seat error, projection, shank clearance and the measured gap to the pocket walls. A failed check stops the recipe.

## Reproduce the revision

The [headless client](../examples/agents/flush_fasteners.py) binds the fixed brief, part, surface point, scene revision and source digest through compact MCP. It replays a specific agent plan without a language model. The [drawings](../examples/agents/flush_cases.py) supply the same independent probe points to both runs. The second assembly is an upright rail bracket with offset panel origins and reversed bore order.

```sh
python3 examples/agents/flush_fasteners.py target/debug/feta --control -o surface
python3 examples/agents/flush_fasteners.py target/debug/feta -o recessed
```

The control repeated the surface fit on main `a28c65c` with the same installed hardware, dimensions and stock list. Each revised run adds a transaction preview. Display calls increased from 17 to 18 and bracket calls from 16 to 17 including setup, discovery, export and verification. Positive projection means proud of the exterior. All dimensions below are in mm.

| Assembly | Stock length | Head projection | Tip projection | Misses at 0.05 mm | Peak GLB error |
| --- | ---: | ---: | ---: | ---: | ---: |
| Display, four joints | 40 → 25 | 4 → −0.60 | 9 → −1.40 | 1,104 → 0 of 1,680 | 5.60 → 0.0068 |
| Bracket, two joints | 20 → 8 | 4 → −0.25 | 7 → −0.75 | 552 → 0 of 840 | 4.95 → 0.0069 |

The tips extend 1 mm beyond their nuts. The minimum measured pocket clearance exceeded 0.201 mm in both assemblies. The 15 locked display parts and the bracket stop showed zero drift. Each output directory includes the selection, seed, recipe, scene, GLB, checks and report.

## Scope and references

The task extends the wall-mounted LED enclosure shown in [Claude 3D Builds](https://claude.com/resources/articles/claude-3d-builds) on 21 December 2026. These results compare two Feta workflows on original drawings. The demonstration gives no measured fastener fit.

[FreeCAD](https://github.com/FreeCAD/FreeCAD/blob/fd223d3b2709a8f87e71ba2f3333a88c49812ed6/src/Mod/PartDesign/App/FeatureHole.cpp#L719-L745) separates counterbore width from depth. [BOSL2](https://github.com/BelfrySCAD/BOSL2/blob/bf990e7fec3ab2bc402f7766bffdf81d1ad9b79f/screws.scad#L1792-L1803) describes per-side fit allowance for nut traps. The example uses a custom 7.404 mm opening. The [Unbrako guide](https://unbrako.com/images/downloads/engguide.pdf#page=40) lists a larger 8.25 mm M4 counterbore.

This is a geometric check with smooth hardware envelopes. The open hex seat limits rotation and allows the loose nut to fall out before assembly. Verify actual stock, usable thread, driver access, retention, tolerances and load capacity separately. [Test print](https://help.prusa3d.com/article/modeling-with-3d-printing-in-mind_164135) the fit with the intended material and orientation.
