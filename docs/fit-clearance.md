# Fit assembly clearances

> Clear the brake ducts by at least 1 mm. Check this vane and the other seven. Move only the ones that need it, up to 8 mm. Keep their shapes and everything else fixed.

Search [MCP discovery](agent-interfaces.md#mcp) for `fit clearance`. Use `scene_fit_clearance` when parts may shift independently to make room for a gap. It checks every selected part against all other parts, including the rest of the selection. Contacts between two fixed parts do not count. Avoid selecting fasteners, bonded faces or other parts that must stay in contact.

## Make one revision

Use the picked part, scene revision and brief to identify the allowed names and travel. A standalone call returns a proposed scene and the clearance measurements without changing the session. In this discovery example the visor clips the bezel by half a millimetre.

```json
{
  "scene": {"version": 1, "unit": "mm", "name": "Meter", "parts": [
    {"name": "Bezel", "shape": {"type": "box", "size": [80, 40, 4]}},
    {"name": "Visor", "shape": {"type": "box", "size": [74, 4, 25], "center": [0, 18, 14]}}
  ]},
  "parts": ["Visor"], "clearanceMm": 1, "maxMoveMm": 2
}
```

For a live revision, omit `scene` and put the operation in a [model recipe](model-recipes.md). Put all approved names in `lockParts`. Make the clearance step last so its measurements reflect the final assembly. Send the recipe through a [guarded transaction](guarded-edits.md) with the picked `ifRevision` and `dryRun: true`. Review the reported changes and repeat at the same revision to commit.

- Inspect `clearance.parts` in the step report. Each entry includes the name, rigid translation `offsetMm`, and separate `native` and `packed` measurements. Each lists the closest neighbour, shortest gap in mm and `pointsMm` on the selected surface and its neighbour, respectively. The limiting neighbour can differ between encodings.
- Check `clearance.surfaceOnly` for meshes that cannot enclose other geometry reliably. Open surfaces such as Caldera's brake ducts can still block a vane. For closed, consistently wound shells Feta also checks containment in both directions using the [interference test](spatial-tools.md). Avoid self-intersections and give cavities opposite winding.
- Review the actual export at the committed revision. Use `measure_between` with `glbBase64` to inspect additional pairs. Check mounting, fasteners, tolerances and [assembly paths](disassembly.md) separately. The result verifies distances at rest. It can leave a part unsupported or on the far side of an obstacle.

## Search limits

Supply 1–16 unique names and positive `clearanceMm` and `maxMoveMm` up to 1,000 mm each. The assembly needs at least two parts and supports up to 300,000 triangles. Feta keeps the original shapes, finishes and orientations. It leaves a part in place if it already clears its neighbours in both representations.

For each name in order, Feta tests 16 increasing distances up to the travel limit along the six signed world axes. It refines passing intervals in the first successful set to within 0.001 mm and chooses the shortest of those corrections. The search aims for 0.002 mm extra space for rounding and also tests the requested gap at full travel. It measures the rebuilt native model and a newly exported and reopened Packed GLB before returning the scene.

A narrow gap between samples, a diagonal adjustment or coordinated motion may be missed. Traversal, containment and mesh work have fixed budgets. A failed fit returns no partial scene. Review the allowed displacement and order before retrying.

## Reproduce the benchmark

The [Claude 3D Builds example](https://claude.com/resources/articles/claude-3d-builds) shows a display enclosure. This experiment checks a change to an original display and a vehicle intake. It compares two Feta workflows. The [headless client](../examples/agents/fit_clearance.py) uses a fixed plan for each plain-language request, including the part and source revision. With Python 3.10+, Pillow and a built Feta executable, use fresh output directories.

```sh
python3 -B examples/agents/solid_sections.py target/debug/feta -o out/solid
python3 -B examples/agents/fit_clearance.py target/debug/feta out/solid --control -o out/estimated
python3 -B examples/agents/fit_clearance.py target/debug/feta out/solid -o out/fitted
python3 -B examples/agents/clearance_views.py target/debug/feta out/estimated/caldera
python3 -B examples/agents/clearance_views.py target/debug/feta out/fitted/caldera
```

Both start with the same [solids reconstructed from drawings](solid-sections.md). Four end vanes cross the ducts. The visor sits flush against the bezel and needs room for a 1 mm gasket. The control gets precomputed translations from a native clearance sweep. It moves the lower vanes up 6.08 mm, the upper vanes down 5.08 mm and the visor forward 1.01 mm. The fit receives only the selected names, clearance and travel limits.

### What changed

The control uses Feta 0.2.0-dev at `cccbab2`. The table reports the smallest surface distance in each group, in mm. Both cases started at zero clearance.

| Selected interfaces | Control native | Control Packed | Fitted native | Fitted Packed |
| --- | ---: | ---: | ---: | ---: |
| Four end vanes to brake ducts | 1.0009 | 0.9677 | 1.0266 | 1.0020 |
| Visor to bezel | 1.0100 | 1.0100 | 1.0029 | 1.0029 |

All four end vanes fell below 1 mm after packing the control. A single fit step replaced two groups of estimated translations and met the minimum on all eight vanes. The visor already passed with an estimated offset. The fit found its direction and travel from the geometry alone. Each workflow used 34 MCP calls for Caldera and 22 for Lumen, including discovery, preview, stale revision rejection and independent checks. These counts exclude the control's earlier sweep.

The four middle vanes and 108 other parts stayed fixed, including the grille and lamps. The largest local shape errors over 5,814 held-out points on both faces were 0.084 mm for Caldera and 0.061 mm for Lumen. The three-quarter view compares the right intake against a dense reference with nominal seats chosen from the control sweep before fitting. Mask overlap was 82.61% at the starting position, 99.87% with the estimates and 99.96% after fitting. Even a close visual match can hide a missed clearance.
