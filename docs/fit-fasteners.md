# Fit bolts and nuts to a revised assembly

> Bolt this bezel to the back through all matching holes. Use the shortest M4 stock with at least 2 mm past each nut and 0.15 mm radial clearance. Keep all existing parts fixed.

The agent gets the picked part and scene revision, finds the matching panel and supplies dimensions from the available hardware. Feta locates the holes, chooses the length and fits all the pairs. The example uses an original LED case with four hollow posts. When the bezel grows from 2.5 to 5.5 mm, the same recipe changes from 30 to 35 mm bolts. A correctly seated 30 mm bolt would now project only 0.3 mm past the nut.

For heads and tips that must sit below the outside faces, use the [recessed fit](flush-fasteners.md). It chooses the stock length together with both pocket depths and changes both panels. The surface fit below leaves the panels intact.

## Agent workflow

Discover `fit bolts` over [MCP](agent-interfaces.md#mcp) and inspect `scene_fit_fasteners`. The standalone call returns a proposed scene. In a [recipe](model-recipes.md), use this step with every approved part in the recipe's `lockParts` list.

```json
{
  "op": "scene_fit_fasteners",
  "args": {
    "parts": ["Bezel", "Back"],
    "prefix": "M4",
    "diameterMm": 4, "headDiameterMm": 7, "headHeightMm": 4,
    "nutAcrossFlatsMm": 7, "nutHeightMm": 3.2,
    "stockLengthsMm": [20, 25, 30, 35, 40],
    "minProtrusionMm": 2, "minClearanceMm": 0.15
  }
}
```

- Put the head-side panel first. Both parts must be parallel native [profile extrusions](profile-extrusion.md) with disjoint interiors along their common normal. Their faces can touch. Any gap counts towards the grip. Feta matches all circular through holes by world position, within 0.000001 mm, regardless of sketch origins, extrusion signs or hole order. Each panel needs 1–16 such holes. Use [hole transfer](transfer-holes.md) first if a plate still needs drilling.
- Give 1–64 positive stock lengths measured from the underside of the head to the tip. The shortest acceptable length covers the grip, nut thickness and requested projection. The prefix labels the set. All dimensions come from the agent's inputs.
- Each pair consists of an editable round-headed lathe and a hexagonal extrusion with a circular bore. The first panel's circular hole order sets the names, starting with `M4 1 Bolt` and `M4 1 Nut`. Reserve the whole numbered prefix. To rebuild all pairs already present, review the target names and set `args.replace` to true. This replaces their shapes, keeping their finishes. Use a clean seed if the hole count changes. Preserve [`material.keep_positions`](revolve-profile.md) on the bolts if you edit their finishes later.
- Preview the recipe inside a [guarded transaction](guarded-edits.md) with `dryRun:true` and the reviewed `ifRevision`. Inspect `changedParts`, `bakedParts` and `recipes[0].steps[0].fasteners`. Apply the same transaction at the same revision, require `committed:true` and recheck the final exported GLB, especially after further edits.

## What the fit proves

The report gives the pair count, grip, chosen length, nominal projection past the nut and minimum measured radial gap. Each joint identifies the bolt, nut, under-head seat in metres and unit axis towards the nut. Its `native` and `packed` results include the limiting part, clearance and actual projection. The tool reopens the full Packed assembly and checks bolt and nut dimensions and seating to 0.005 mm.

Feta reserves room around each bore for the head or the nut's full corner circle. For the shaft, it projects triangles that overlap the axial span and subtracts the measured outer shaft radius from the distance to the axis. This includes intervening posts and parts beyond the back face. Slanted obstacles can be rejected conservatively. The mating nut has its own 0.05 mm nominal radial allowance and must clear its shaft. Other surfaces must clear the head and nut envelopes.

These are smooth hardware envelopes for fit review. The checks assume a valid starting assembly. They omit threads, tool access, installation paths, preload and strength. Verify real hardware dimensions and fastening requirements separately.

## Reproduce the revision

The [headless client](../examples/agents/fit_fasteners.py) binds a fixed plain-language request to each selected part, revision and source digest. It exercises the agent's planned operations directly, without an external model. Its [independent drawings](../examples/agents/fastener_cases.py) define the test points and the control geometry.

```sh
python3 examples/agents/fit_fasteners.py target/debug/feta --control -o control
python3 examples/agents/fit_fasteners.py target/debug/feta -o fitted
target/debug/feta visualize fitted/revised/scene.json --compare fitted/case/scene.json -o review.html
```

Open the [offline comparison](disassembly.md#compare-two-revisions) and isolate `M4 1 Bolt`. Its overall length including the head changes from 34 to 39 mm.

The control calculates a separate turn and extrusion for each pair. It also tries the unchanged original recipe on the thicker bezel. The fitted run reuses the original step on the revised unbolted case. Both runs repeat the task on a vertical bracket with reversed hole order.

The fitted run also starts from the complete bolted model and tests “Make this bezel 3 mm thicker and refit the bolts to the same requirements. Keep the nuts and everything else fixed.” It combines [`scene_extend`](extend-part.md) with `scene_fit_fasteners` and `args.replace` in one transaction. Only the bezel and the four bolts may change. The exported GLB must match the fresh fit byte for byte. Each case directory includes the selection, seed, recipe, editable scene, Packed model, surface checks and report.

### Measured results

The control used Feta main `c412cb8`. Counts include discovery, preview, commit, export and verification after loading each fixture. The table uses correctly recalculated control geometry and the same drawing points for both runs.

| Task | Recipe steps, control → fitted | MCP calls, control → fitted | Peak GLB error in mm, control → fitted | Minimum fitted shaft gap |
| --- | ---: | ---: | ---: | ---: |
| Case, 30 mm stock | 8 → 1 | 16 → 15 | 0.00891 → 0.00641 | 0.193 mm |
| Thicker bezel, 35 mm stock | 8 → 1 | 16 → 15 | 0.00891 → 0.00641 | 0.193 mm |
| Bracket, 20 mm stock | 4 → 1 | 16 → 15 | 0.00891 → 0.00656 | 0.243 mm |

Replaying the **unchanged** control recipe on the thicker bezel put all four heads 3 mm too deep. It missed 576 of 1,464 surface checks at 0.05 mm tolerance. The unchanged fit recipe passed all 1,464. Refitting the assembled case also preserved all 20 locked parts, including the nuts.

The challenge extends the LED case shown in [Claude 3D Builds](https://claude.com/resources/articles/claude-3d-builds) on 21 December 2026. The [FreeCAD Fasteners Workbench](https://github.com/shaise/FreeCAD_FastenersWB) documents attaching screws to circular edges. Feta uses the paired panels to derive grip and choose stock. The measurements here compare Feta workflows on the same original drawings.
