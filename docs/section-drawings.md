# Loft a surface from section drawings

> Give this visor the curled lip in the section drawings. Leave the display, case and mounting posts fixed.

Search [MCP discovery](agent-interfaces.md#mcp) for `section drawings`. With the selected part, scene revision and dimensioned sections, the agent can use `fit_surface_sections` to produce an editable [spline surface](spline-surfaces.md). Each drawing shows a different cut across the part. To use both edges together, [fit a closed solid](solid-sections.md). For perspective photos of the same marked surface use [calibrated views](fit-surface-views.md).

## Register the cuts

* Supply 2–64 ordered PNG or JPEG images as base64. Derive each drawing plane from the dimensions and datums. `origin` is the world position of the **outer** top left image corner, including margins. `right` and `down` are independent world displacements per pixel. Use the same `unit` for these, the tolerance and any checkpoints. The tool cannot infer an unknown scale or camera.
* Keep a clear border. Use `mode` (`auto`, `dark`, `light` or `alpha`) and optional `threshold` to isolate a single stroke or filled section. Each occupied column must have one unbroken run of ink and touch the next run, at least diagonally. Keep dimensions and text off the trace. Gaps, branches, clipped edges and multiple outlines need a cleaner input.
* Pick one `trace` across the set. For a run spanning rows 2 through 4, `center` (default) gives 3.5, `upper` gives 2 and `lower` gives 5. Column 0 has centre 0.5. Upper and lower refer to the image, irrespective of the plane's orientation.
* Keep the same start and end features on each cut. Feta matches fractional horizontal position across the ink span. Images can differ in width and resolution. For uneven spacing pass increasing station values in `v`, one per section. Set `flip` to reverse the surface normal. If two very wide drawings require knots less than one ten-millionth of the span apart, Feta rejects that spacing. Use a common horizontal resolution and check against the original measurements.

The discovery example fits two small arches, 12 mm apart. The first occupied column is at pixel centre 1.5, so the surface starts at world X = 0 mm.

```json
{
  "name": "Canopy", "unit": "mm", "tolerance": 0.1,
  "sections": [
    {"down": [0, 0, -1], "imageBase64": "iVBORw0KGgoAAAANSUhEUgAAAAsAAAAHCAAAAAD7BeiBAAAAKUlEQVR4nGP8zwAHTAgmAwsDAwMDIwPDfwibkeE/hGD8zwjVgWCh6wUATscIDWDorjQAAAAASUVORK5CYII=", "origin": [-1.5, 0, 4.5], "right": [1, 0, 0]},
    {"down": [0, 0, -1], "imageBase64": "iVBORw0KGgoAAAANSUhEUgAAAAsAAAAHCAAAAAD7BeiBAAAAKUlEQVR4nGP8zwAHTAgmAwsDAwMDIwPDfwibkeE/hGD8zwjVgWCh6wUATscIDWDorjQAAAAASUVORK5CYII=", "origin": [-1.5, 12, 4.5], "right": [1, 0, 0]}
  ]
}
```

## Verify and apply the fit

Feta starts at the corners and adds controls at the largest residual. Different image resolutions share knot positions. A missing control on another row is interpolated between neighbouring samples. Each original column remains a measurement. The fit reserves half the tolerance for tessellation. The default limits are 64 rows and 64 columns of controls. Lower `maxRows` or `maxColumns` to constrain complexity. Each image can have up to 4,194,304 pixels, with 16,777,216 across one fit and at most 16,384 traced columns and checkpoints combined.

Check `report.sectionTrace.columnsPerSection`, `selectedRows` and `selectedFractions` in the report. `worstGridIndex` gives the zero-based section and column within its ink span. Supply independent XYZ `checkpoints` between cuts to test shapes that agree at every section but differ in between. They play no part in fitting. A passing result checks every measurement against both native and decoded Packed triangles. This measures distance from the supplied points to the mesh. It cannot verify unseen detail, establish a continuous error bound between measurements or guarantee a closed solid.

The standalone tool leaves the scene untouched. Use the returned part in metres only on `pass`. For revisions, put the generator in an [assembly recipe](assembly-recipes.md) with `replace: true` and name the approved parts in `lockParts`. Preview and commit the same [guarded transaction](guarded-edits.md) with the selected revision. Export the editable scene and GLB together and recheck the assembly.

## Reproduce the comparison

The [headless example](../examples/agents/section_drawings.py) uses fixed requests, surface picks, revisions and [synthetic drawings](../examples/agents/section_survey.py). It exercises the sketch and targeted revision workflow described in [Claude 3D Builds](https://claude.com/resources/articles/claude-3d-builds). The numbers compare Feta paths only. The example supplies the agent plan for each request and assumes known drawing planes.

With Python 3.10+, Pillow and a built Feta binary, run each case in a fresh directory. Run the last command on each Caldera output to score the fixed three-quarter view.

```sh
python3 -B examples/agents/section_drawings.py target/debug/feta --control -o out/five
python3 -B examples/agents/section_drawings.py target/debug/feta --dense-control -o out/dense
python3 -B examples/agents/section_drawings.py target/debug/feta -o out/traced
python3 -B examples/agents/intake_views.py target/debug/feta out/traced/caldera
```

Five cuts per part cover eight Caldera intake vanes and one Lumen visor. Both controls use `fit_surface` with XYZ points sampled from the same 45 images. The new path reads all 20,745 upper-edge columns internally. Each path took 18 MCP calls for Caldera and 16 for Lumen, including discovery and verification.

| Input per cut | Client XYZ points | Peak vane error | Peak visor error | Checks over 0.30 mm | Right intake mask IoU |
|---|---:|---:|---:|---:|---:|
| 5 points | 225 | 0.483 mm | 0.865 mm | 453 | 99.41% |
| 21 points | 945 | 0.079 mm | 0.137 mm | 0 | 99.78% |
| 461 traced columns | 0 | 0.103 mm | 0.139 mm | 0 | 99.76% |

The 2,907 checks use independent samples of the analytic reference between cuts on reopened GLBs. The mask covers the four right vanes. Its high overlap even on the five-point fit hides misses at the shoulders. All 91 locked Caldera parts, including the lamps and grille, and 17 locked Lumen parts had zero measured drift. The denser XYZ control achieved slightly smaller errors. The new path removes client-side tracing and sampling while staying within tolerance.

The images cost more to send. With compact JSON, the two recipes together used 362,156 bytes for the drawings versus 50,323 for the denser XYZ control. When accurate XYZ samples already exist, pass those directly to `fit_surface`.

## Continue to print plates

The fitted parts are open surfaces. The following checks add [editable walls](thicken.md), then orient only the changed parts for a [first layer](first-layer.md) on a 340 × 320 × 200 mm bed.

```sh
python3 -B examples/agents/thicken.py target/debug/feta out/traced -o out/walls
python3 -B examples/agents/first_layer.py target/debug/feta out/walls -o out/plates
```

All nine solids closed with zero boundary edges. The minimum sampled walls were 1.17 mm on the 1.2 mm vanes and 1.97 mm on the 2 mm visor. The three reopened 3MF plates preserved 23,152 triangles with less than 0.00002 mm vertex error. Check supports, printer margins and fit before fabrication. These are digital checks only.
