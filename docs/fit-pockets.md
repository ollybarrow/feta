# Seat inserts in a panel

“Recess this bezel for the glass with 0.25 mm side clearance. Leave the rest fixed.”

An agent can use [Build station](disassembly.md#present-and-edit-a-model) to identify the panel from a pick. The glass must already be in its intended position. Feta infers which face to cut and how far to cut from the glass itself. A ledge forms around the existing through window. The four mounting holes stay open.

## Ask for a proposal

Search [MCP discovery](agent-interfaces.md#mcp) for “fit pockets” and inspect `scene_fit_pockets`. Given the matching scene at revision 1, the following call proposes a cut without changing the session.

```json
{
  "name": "scene_fit_pockets",
  "arguments": {
    "parts": ["Bezel"],
    "fromParts": ["Glass"],
    "clearanceMm": 0.25,
    "minFloorMm": 1,
    "ifRevision": 1
  }
}
```

- Select one [profile extrusion](profile-extrusion.md) or a box with a unique thinnest dimension. Use 1–8 distinct insert names in `fromParts`. An insert must reach one face, penetrate the stock and stop before the opposite face. Use [a through opening](fit-opening.md) for a component that passes all the way through.
- Give the minimum side clearance in mm, from 0.01 to 10. Feta offsets the silhouette of the **entire** insert along the panel normal, including overhangs. Name a separate stem if a flange must stay outside. Each insert can have up to 1,024 triangles and a single connected outline of up to 512 vertices. The expanded rim must fit within 4,096 points.
- The floor is flat at the deepest point of the insert. `minFloorMm` sets the required thickness between that plane and the other panel face, excluding existing through holes. Its default is 0.1 mm. Feta checks this limit strictly on float32 bounds. Allow design margin because rounding can put a nominally equal floor just below the limit.
- Pockets can start from either side. Their projections must be disjoint, even on opposite sides. A through hole inside a pocket continues from its floor to the opposite face. Crossing a hole rim or the outside edge fails. The panel, holes and pocket boundaries share an 8,192-point limit.

## Protect and check the assembly

In a [model recipe](model-recipes.md), use the arguments above without `ifRevision`. Lock every other part, including all inserts, with `lockParts`. Put the revision on the enclosing [transaction](guarded-edits.md). Preview with `dryRun`, then apply on the same revision after review. Check `committed` and `changedParts`.

**Keep the uncut source and recipe.** The resulting panel is a single indexed mesh in `bakedParts`. Change its dimensions or move an insert on the original assembly, then reapply the recipe. Place native operations such as [mounting holes](transfer-holes.md) before the pocket step.

Inspect `pockets` on the proposal or the recipe step. Each entry follows the order of `fromParts` and includes the extrusion face, `depthMm`, `remainingMm` and a [surface check](surface-checks.md) for the walls and floor. Each minimum projected gap must be within 0.05 mm above the requested clearance. Feta checks the original and decoded Packed meshes for a closed, oriented panel and contact within 0.001 mm. One contact cannot establish bearing area, retention, structural safety or a collision-free assembly path. Inspect other parts and manufacturing allowances separately.

## Reproduce the comparison

Anthropic’s [21 December 2026 LED enclosure example](https://claude.com/resources/articles/claude-3d-builds) shows an assembled product, exploded parts and a stress estimate. Its [Change workflow](https://support.claude.com/en/articles/19151300-get-started-with-claude-3d-builds) accepts a selection and a description. We added a flush glass seat to an original enclosure. The distinction between a depth-limited pocket and a through cut follows [FreeCAD Pocket](https://github.com/FreeCAD/FreeCAD-documentation/blob/main/wiki/PartDesign_Pocket.md) and [CadQuery cutBlind](https://cadquery.readthedocs.io/en/latest/classreference.html#cadquery.Workplane.cutBlind).

The [headless client](../examples/agents/fit_pockets.py) supplies the agent decisions for [two example briefs](../examples/agents/pocket_cases.py). It binds a selection to the source digest and revision. A connected agent still interprets arbitrary requests. To test a real selection, open the display seed in Build station, pick the bezel and use the exact opening sentence. The client accepts the saved request with `--display-pick FILE`.

These developer commands use Python 3.10 or newer. For the historical control use a binary built from [913feb0](https://github.com/ollybarrow/feta/commit/913feb0242e4202d9628d2f0d9b8588c4452a7b9) on the first Python command. Both runs also work on the new build.

```sh
cargo build --locked
python3 -B examples/agents/fit_pockets.py target/debug/feta --control -o baseline
python3 -B examples/agents/fit_pockets.py target/debug/feta -o fitted
```

The through cutter correctly refuses the shallow inserts. Its control measures the unchanged panel. A second control joins two display layers of the right dimensions. That passes every surface sample but leaves 444 non-manifold edges at the seam. Check `report.json` for both results. The fitted cases include the before and after GLBs, a replay recipe, independent checks and two offline views. Open `review.html` to compare the panel without the inserts obscuring the seats. Open `assembly.html` to inspect the installed parts. The offline viewer shows the glass as opaque. For a translucent view of the LEDs, use [studio rendering](rendering.md#render-a-studio-photograph) on `display/model.glb`.

These results use the same drawing points and a 0.05 mm tolerance on the reopened Packed files. The uncut column counts misses after the through cutter refused the request.

| Assembly | Uncut misses | Fitted misses | Fitted peak error | Parts kept fixed |
| --- | ---: | ---: | ---: | ---: |
| Beacon display, 0.7 mm glass seat | 320 / 1,136 | 0 / 1,136 | 0.0074 mm | 17 |
| Remote plate, 1.5 mm badge and 3 mm dial seats | 649 / 937 | 0 / 937 | 0.0075 mm | 2 |
| Same recipe, badge moved 5 mm right and 4 mm up, dial seat deepened to 4.2 mm | 649 / 937 | 0 / 937 | 0.0075 mm | 2 |

Each fitted panel was one closed component with zero non-manifold edges. The smallest measured side gaps rounded to 0.251 mm for a requested 0.25 mm. These are geometric measurements on the examples. Physical fit still depends on fabrication tolerances.
