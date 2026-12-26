# Fit a removable service hatch

> Fit a removable service hatch here so the Controller and Socket come out together with at least 1 mm clearance. Keep everything else fixed.

A person can point to a panel and describe the change. The agent binds the pick to the reviewed scene and revision, identifies everything that travels with the board and searches [MCP discovery](agent-toolkit.md) for “access hatch”. Feta infers the exit face from the assembly.

## Plan one change

On the original display in the [headless example](../examples/agents/fit_hatch.py), a standalone call proposes an editable scene without changing the session.

```json
{
  "name": "scene_fit_hatch",
  "arguments": {
    "parts": ["Back"],
    "fromParts": ["Controller", "Socket"],
    "cover": "Hatch",
    "clearanceMm": 1,
    "flangeMm": 10,
    "thicknessMm": 2,
    "stockLengthsMm": [8, 10, 12, 16],
    "ifRevision": 1
  }
}
```

Use one [profile extrusion](profile-extrusion.md) or box with a unique thinnest dimension. Include 1–16 distinct components behind the same face, including overhangs and connectors. Use a fresh name for the cover. All input lengths are in millimetres.

1. Feta surrounds the combined rectangular footprint with `clearanceMm` (0.1–10) and a 0.02 mm allowance per side for tessellation. It rounds the corners to the requested clearance and checks the actual opening. Existing holes stay in the panel.
2. The cover is `thicknessMm` (0.5–50) thick and overlaps the opening by `flangeMm` (8–100) on all four sides. The full rectangular footprint must fit on the original stock without covering a cut. Both parts get matching 3.6 mm bores at half the overlap beyond each corner.
3. The [fastener fitter](fit-fasteners.md) uses 3 mm shanks, 5.5 × 3 mm heads and nuts 5.5 mm across flats by 2.4 mm thick. It selects the shortest supplied under-head length that projects at least 1 mm beyond the nut. The example needs 10 mm bolts for a 5 mm grip and 2.6 mm projection.
4. Feta checks the straight withdrawal of the lid and the module on native and reopened Packed geometry. Inspect `hatch.nativeGapMm` and `hatch.packedGapMm` for the minimum lateral gap along the module path. The report also gives the opening and cover sizes in panel coordinates and the measured hardware fit.

For a [recipe](model-recipes.md), put all existing parts except the target panel in `lockParts`. Use the same arguments without `ifRevision` inside the step. Preview the [transaction](guarded-edits.md) with `dryRun` and commit against the same revision. Expect one panel change and nine additions. Replay on a fresh uncut seed when the board or its socket moves. Keep the seed and recipe with the export.

## Review access

Pass `hatch.motion` as the plan to `simulate_motion` on the revised scene. Request the animated GLB with `includeModel`. The cover and released bolts withdraw together. After a short pause the internal parts follow, clearing the outer face by 10 mm. These movements leave the editable assembly in its original seated pose.

This is a clearance study. It assumes the nuts are retained inside, the bolts are unthreaded before pulling and the module is free of any restraints or cables. In a physical build secure the nuts before closing the housing. Retainers, thread engagement, tool access and loads need separate design checks.

The geometric check covers the whole stroke, including between animation samples. For each triangle within the travel depth it checks the projection against the moving rectangle, including obstacles entirely inside that footprint. This can reject a path that would fit around an irregular outline. The simulation separately samples the named module against the cut panel.

## Reproduce the benchmark

The [Claude 3D Builds display](https://claude.com/resources/articles/claude-3d-builds) from 21 December 2026 shows a separate rear cover over a board. It gives no extraction measurements. These tests use [original Feta assemblies](../examples/agents/hatch_cases.py). The shared hole pattern follows the approach in [CadQuery 2.8.0’s enclosure example](https://github.com/CadQuery/cadquery/blob/v2.8.0/doc/examples.rst#L1051-L1161). The withdrawal check uses the principle of a [linear sweep](https://dev.opencascade.org/doc/refman/html/class_b_rep_prim_a_p_i___make_prism.html).

The example replays a fixed interpretation of each brief over MCP. A connected agent handles new requests. Developers can run both paths with fresh output directories.

```sh
cargo build --locked
python3 -B examples/agents/fit_hatch.py target/debug/feta --control -o target/board-only
python3 -B examples/agents/fit_hatch.py target/debug/feta -o target/hatches
```

The existing [opening tool](fit-opening.md) requires a part spanning both panel faces. For the recessed board the control instead cuts a rectangle sized to the board alone with 1 mm clearance. A negative drawing margin indicates how far the connector projects past the cut edge.

| Case | Board-only margin | Fitted opening | Minimum Packed path clearance |
| --- | ---: | ---: | ---: |
| Display with right-hand socket | −7.50 mm | 62.54 × 30.04 mm | 1.016 mm |
| Wider socket moved left, same recipe | −13.00 mm | 68.04 × 30.04 mm | 1.016 mm |
| Sensor and plug through the side | −6.00 mm | 38.04 × 31.04 mm | 1.016 mm |

All three fitted cases cleared the housing by 10 mm. The agent reopened the complete GLBs and compared 1,392 aperture and mounting-hole wall samples to independent drawings. Worst error was 0.0073 mm or less against a 0.025 mm limit. The 18, 18 and 4 locked parts respectively retained their original definitions and exported bounds. Each output includes the seed, request, plan, model and checks. The fitted outputs also include the motion plan, simulation report and animated GLB.
