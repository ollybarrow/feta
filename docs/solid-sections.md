# Recover a solid from both edges of a drawing

> Match both faces of this visor to the drawings. Taper from 5 mm at the bezel to 2 mm at the lip. Leave the display, case and mounting posts fixed.

Search [MCP discovery](agent-interfaces.md#mcp) for `solid sections`. Give `fit_solid_sections` a name, the calibrated cuts, a tolerance and the minimum allowed wall in mm. The agent gets an editable, capped `section_loft` in metres if the fit passes. The standalone tool keeps the current scene unchanged.

For a single stroke use [surface sections](section-drawings.md). For a constant distance along the surface normal use [scene_thicken](thicken.md). A depth measured down the page can differ considerably from the thickness along the normal.

## Register the drawings

* Supply 2–64 filled PNG or JPEG sections on distinct parallel planes in order. Use known dimensions to map the outer top left corner, including margins, to `origin`. Supply independent world steps per pixel for `right` and `down`. Keep their directions aligned across images. The agent can reverse the entire sequence. Feta determines the winding.
* Follow the [image and threshold rules](section-drawings.md#register-the-cuts). Keep a clear border and one connected vertical run per occupied column. Holes, branches, gaps and unknown camera poses need other inputs. Feta traces both boundaries of each run at the column centre. Keep the first and last occupied columns on corresponding features. The fitter aligns intermediate samples by fractional width.
* Use `unit` for world vectors, tolerance and optional XYZ `checkpoints`. It defaults to metres. Supply increasing `v` values in drawing order for uneven spacing. Otherwise the fit uses uniform intervals. Each drawing may contain up to 4,194,304 pixels, with 16,777,216 total. Both edges count towards 16,384 measurements including checkpoints.

In the discovery example, two sections sit 12 mm apart.

```json
{
  "minWallMm": 0.8, "name": "Taper", "tolerance": 0.2, "unit": "mm",
  "sections": [
    {"down": [0, 0, -1], "imageBase64": "iVBORw0KGgoAAAANSUhEUgAAAAsAAAAKCAAAAABHm/tfAAAAIUlEQVR4nGP8zwAHTAxIACH+H1kcF5sFSRsLkn5GHOYDAIx+Bg/DJTEcAAAAAElFTkSuQmCC", "origin": [-1.5, 0, 8], "right": [1, 0, 0]},
    {"down": [0, 0, -1], "imageBase64": "iVBORw0KGgoAAAANSUhEUgAAAAsAAAAKCAAAAABHm/tfAAAAIUlEQVR4nGP8zwAHTAxIACH+H1kcF5sFSRsLkn5GHOYDAIx+Bg/DJTEcAAAAAElFTkSuQmCC", "origin": [-1.5, 12, 8], "right": [1, 0, 0]}
  ]
}
```

## Verify the revision

Feta keeps every drawing plane, fits each face separately and reserves half the tolerance for tessellation. The faces share subdivision positions before Feta joins the ends and caps the loft. Keep `maxRows` at least as large as the number of drawings. It and `maxColumns` default to 64 controls per direction per face. A loft can contain up to 1,024 rings, 256 vertices per ring and 100,000 triangles.

Check `report.sectionTrace` for coverage. `minSectionDepthMm` measures the smallest paired depth at the traced and tessellated columns. The `native` and `packed` reports separately check topology, sampled wall thickness along inward normals and distances to the nearest triangle. The checks include every traced point and any extra checkpoints. Only the traced points guide the fit. The samples cannot prove a continuous minimum wall or exclude interference with neighbours.

For a revision, use the selected part name and source revision. Put the generator in an [assembly recipe](assembly-recipes.md) with `replace: true`, list approved parts in `lockParts`, then preview and commit the same [guarded transaction](guarded-edits.md). Inspect `changedParts` and the recipe measurements. Retain the recipe and drawings for further edits. Export scene and GLB at the committed revision and verify the reopened assembly.

## Repeat the benchmark

The [headless client](../examples/agents/solid_sections.py) uses drawings to revise a selected part for printing, following the workflow described by [Claude 3D Builds](https://claude.com/resources/articles/claude-3d-builds). It supplies a fixed plan for each plain-language request. The measurements compare two Feta paths on identical [synthetic drawings](../examples/agents/solid_survey.py). With Python 3.10+, Pillow and a built Feta binary, use fresh output directories.

```sh
python3 -B examples/agents/solid_sections.py target/debug/feta --control -o out/offset
python3 -B examples/agents/solid_sections.py target/debug/feta -o out/solid
python3 -B examples/agents/intake_views.py target/debug/feta out/offset/caldera
python3 -B examples/agents/intake_views.py target/debug/feta out/solid/caldera
python3 -B examples/agents/first_layer.py target/debug/feta out/solid -o out/plates
```

Each part uses five drawings of 231 occupied columns. The control fits one edge and offsets along its normals by 1.2 mm on Caldera and 3.2 mm on Lumen. The second fit uses the same drawings and an independent spline for each boundary. Both require a 0.8 mm sampled wall. The Caldera rear recess has broad lands at its edges and closes at the outer end. The visor levels out at the lip.

For each face, 323 unrounded XYZ probes per part fall between drawing planes and pixel columns. The scorer measures unsigned nearest-triangle distances on the reopened GLB. These distances can be smaller than the difference in depth along a particular cut.

| Assembly | Peak error on second face, offset | Peak error on second face, both edges | Probes over 0.30 mm, offset → both edges |
| --- | ---: | ---: | ---: |
| Eight intake vanes | 12.535 mm | 0.084 mm | 2,584 → 0 of 5,168 |
| Display visor | 2.007 mm | 0.061 mm | 247 → 0 of 646 |

The fixed three-quarter view compares the four visible right vanes with a dense independent reference. Visible mask overlap rose from 91.56% to 99.98%. All 91 other Caldera parts, including both lamps and the grille, and all 17 other Lumen parts kept their definitions and exported bounds. Combined recipe steps dropped from 11 to 9. Both workflows used 34 MCP calls before plate preparation.

The last command prepares only the nine fitted parts at full scale. With [first-layer checks](first-layer.md), sampling face normals alone left the visor and one vane without a passing pose. Trying support planes across separate edges placed all eight vanes on two plates and the visor on a third. The client checked all 72,708 triangles against a separate 3MF export. For a 0.2 mm first layer, the smallest measured section was 251.75 mm² and the smallest balance margin was 0.329 mm.

All nine parts have overhangs. Check supports, bed adhesion and physical fit separately. The [assembly clearance example](fit-clearance.md) uses these solids to clear the duct edges and make room for a gasket.
