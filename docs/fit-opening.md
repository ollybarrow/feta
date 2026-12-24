# Fit a panel opening to a part

“Fit this bezel around the keyed port with 0.25 mm of clearance. Keep the screen opening and mounting holes fixed.”

Point at the bezel in [Build station](disassembly.md#present-and-edit-a-model) or name it in the request. The connected agent identifies the part that must pass through the panel. Feta cuts an editable opening that follows the part’s outline, including recesses. The agent can run the same recipe on a fresh panel when the port moves or changes shape.

## Agent workflow

Search [MCP discovery](agent-interfaces.md#mcp) for “fit opening”. Use the selected panel and the revision of the reviewed scene for a read-only preview.

```json
{
  "name": "scene_fit_opening",
  "arguments": {
    "parts": ["Bezel"],
    "fromPart": "Keyed port",
    "clearanceMm": 0.25,
    "ifRevision": 1
  }
}
```

- Use a profile extrusion or a box with a unique thinnest dimension. Feta infers the insertion direction from the extrusion or the box thickness. A box becomes a rectangular profile extrusion. An existing extrusion retains its outline, prior cuts, plane, origin, signed depth and tolerance. A new opening must fit inside the panel and clear the existing cuts.
- Name one other part whose bounds reach both panel faces. Feta projects the **whole mesh** along the panel normal and takes the union of the projected triangles, including sloped sides. This includes flanges. If only a stem passes through, model the stem separately and name it. For a bolt pattern derived from existing bores use [mounting hole transfer](transfer-holes.md).
- Supply 0.01–10 mm of side clearance. The offset rounds convex corners with a small allowance for faceting. A hollow component produces one outer cut. The panel cannot retain floating islands inside it. The component may have up to 1,024 triangles, with one connected silhouette of 3–512 exterior vertices. The offset must produce one simple polygon of 3–4,096 vertices.

### Check the result

Feta checks that every projected triangle lies inside the cut and measures its distance to the boundary. It also checks the closest surface gap on the assembled pair before and after Packed GLB encoding. The three minima in `opening.projectedGapMm`, `nativeGapMm` and `packedGapMm` must each fall between the requested clearance and 0.05 mm above it. A minimum alone can miss an oversized opening. [Open CASCADE’s distance API](https://dev.opencascade.org/doc/refman/html/class_b_rep_extrema___dist_shape_shape.html) also treats containment separately from surface distance.

Use a [recipe](model-recipes.md) with every other part locked. Preview the transaction, check the changed part and commit against the same revision. Reopen the assembly GLB with [`measure_between`](spatial-tools.md) and [`verify_surfaces`](surface-checks.md). The returned `opening.check` samples up to 128 midpoints on the new wall. These points check delivery of the generated shape. Use independent drawing points to check design intent.

The checks apply to the tessellated parts and straight insertion through this panel. Sample curved references finely enough for the intended fit. Check other obstructions, rotation, manufacturing variation and strength separately. The cut has no live link to its reference. Replay on the source panel before the cut, keeping all other approved openings.

## Reproduce the benchmark

Anthropic’s [21 December 2026 LED enclosure example](https://claude.com/resources/articles/claude-3d-builds) shows the assembly, exploded parts and a stress test. Its [Change workflow](https://support.claude.com/en/articles/19151300-get-started-with-claude-3d-builds) takes a selection and a description. We added a keyed connector to an original display and tested the same task on a cross slide. The control on [db6e067](https://github.com/ollybarrow/feta/commit/db6e06715cf2a61e5542618efcf7c9bb2376a862) recomputes a tight rectangle with 0.25 mm on each side for each layout. An agent could also have calculated a custom polygon externally. We did not run Claude.

The [benchmark](../tests/modelling_tools/panel_fit.py) reopens each GLB and checks independent drawing points along edges, inside corners and rounded tips at three depths. The revised port moves 12 mm, widens from 18 to 22 mm and changes its key from 6 to 10 mm. The original recipe runs unchanged. On the calibrated 187.4 mm display and a 32 × 26 mm cross shaft we measured the following peak distances to the exported wall.

| Case | Points | Rectangle | Fitted opening |
| --- | ---: | ---: | ---: |
| Original port | 132 | 2.000 mm | 0.00186 mm |
| Revised port | 132 | 2.000 mm | 0.00186 mm |
| Cross slide | 192 | 9.000 mm | 0.00186 mm |

Both approaches gave a closest gap within 0.002 mm of 0.25 mm. The rectangle missed 276 of 456 points at 0.05 mm tolerance. The fitted openings passed all 456. All 4,428 decoded vertex positions across the 20 locked parts in the revised display and slide stayed unchanged.

These developer commands run both approaches and replay the display recipe.

```sh
cargo build --locked
feta="$PWD/target/debug/feta"
python3 -B examples/agents/calibrate.py "$feta" --case display -o calibration
display=calibration/display/scene.json
python3 -B tests/modelling_tools/panel_fit.py "$feta" --display "$display" --control -o rectangles
python3 -B tests/modelling_tools/panel_fit.py "$feta" --display "$display" -o panels
python3 -B examples/agents/fit_opening.py "$feta" panels/revised/blank.json \
  panels/revised/request.json --recipe panels/display/recipe.json -o result
```

The [agent example](../examples/agents/fit_opening.py) writes `review.html`, `detail.html`, the GLB, editable scene, request, recipe, checks and report. Compare `drawing.json` and `measured.json` in each benchmark case for the independent checks.

The host agent interprets the request and chooses `--from-part 'Keyed port' --clearance-mm 0.25` or confirms that a saved recipe matches the new intent. The offline viewer supplies the pick and review. For a fresh viewer request, the host must supply its exact source scene with `--from-viewer` to bind the digest and revision. A pin alone cannot identify the file.
