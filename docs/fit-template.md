# Fit panel openings from an angled template

> Cut the window in this bezel to match the angled template. Keep the mounting holes. Work to 0.15 mm and leave everything else fixed.

The agent needs the reference image and a dimensioned panel. It binds the selected name and revision to the request and searches [MCP discovery](agent-toolkit.md#discover-capabilities) for `fit perspective template`. Feta locates the four sides, recovers the metric plane and returns editable through cuts. No corner picks or camera pose are required.

## Try a proposal

These MCP `tools/call` parameters use the built-in example. A 48 × 32 mm blank becomes a rectangular [profile extrusion](profile-extrusion.md) with a centred 16 × 10 mm window. The call leaves the active session unchanged.

```json
{"name":"scene_fit_template","arguments":{"imageBase64":"iVBORw0KGgoAAAANSUhEUgAAAIAAAABgAQAAAAD9AUfkAAAAOklEQVR4nGP8z4AKmBhGtAALAwMjEvf/oHHYsBZggVD/GWChP1gcNoQFoGHKiFvFqAD1BRhHy1MUAAD+1wTEey0I3QAAAABJRU5ErkJggg==","parts":["Cover"],"scene":{"name":"Dial","parts":[{"name":"Cover","shape":{"size":[48,32,2],"type":"box"}}],"unit":"mm","version":1},"toleranceMm":0.4}}
```

For a live edit, omit `scene`, name one target in `parts` and supply `ifRevision`. Use the same arguments without `ifRevision` in a [model recipe](model-recipes.md) step. Put every approved neighbour in `lockParts`. Preview the recipe in a transaction with `dryRun:true` and the picked revision. Check `changedParts` and each action in `recipes[0].steps[0].template.features` before committing at that revision.

- By default Feta adds missing cuts and keeps exact native dimensions for matching cuts within `toleranceMm` (0.01–2 mm). Check the proposed count against the brief.
- For a replacement stencil set a positive `maxChangeMm` (up to 100 mm). Every opening must match a unique existing opening of the same kind. Feta keeps matches within tolerance and revises larger changes within the budget. The bound is centre displacement plus radius change for circles, or the largest corresponding corner displacement for rectangles.
- Both modes preserve holes absent from the image. Competing matches, overlapping cuts and failed checks reject the proposal. If only the window may change, check the revised index and require every matched bore to be `preserved`.

## Image and measurement contract

Use one flat, high-contrast stencil with a solid foreground, a sharp rectangular outside edge and background on all sides. It must represent the full panel width and height, even for stock with rounded corners. The selected box needs one thinnest dimension. For a rectangular extrusion its sketch defines the plane. Image right and up mean positive XY, XZ or YZ in sketch order, independent of extrusion sign. Verify orientation and physical dimensions independently. A mirrored image or wrongly scaled stencil can fit perfectly.

Supply a base64 PNG or JPEG with 1–32 clear circular or axis-aligned rectangular holes. The [vision settings](vision-tools.md) `mode`, `threshold` and `crop` are optional. Keep the image upright. Each side must span at least 32 pixels along its main axis with slope magnitude at most 0.75 relative to that axis. Avoid severe foreshortening. Half the largest one-pixel step at the corners (`cornerPitchMm`) must fit within tolerance. Each opening needs at least eight such steps across both dimensions. The mask allows 32,768 boundary edges including at most 16,384 hole edges.

The four fitted lines intersect at `cornersPx`, clockwise from top left in crop coordinates. Feta applies a [four-point perspective transform](https://github.com/opencv/opencv/blob/5.1.0/modules/geometry/include/opencv2/geometry/2d.hpp#L895-L914) to the threshold crossings **before** fitting shapes. An ellipse's apparent centre can move under perspective. Each feature reports the observation relative to the panel centre in mm, its zero-based native hole index and the action. Preserved dimensions can differ from the observation.

Feta requires one closed, positive-volume solid. It checks the corrected crossings at mid-thickness against side triangles in the native mesh and a reopened Packed GLB. `nativeMaxMm` and `packedMaxMm` measure sample agreement with the image. Check the actual export against independent dimensions using [surface measurements](spline-surfaces.md). This method assumes a single plane and a [lens-corrected image](https://www.mathworks.com/help/vision/ug/measuring-planar-objects-with-a-calibrated-camera.html). It cannot infer hidden depths, compensate for shadows or distinguish an occlusion from a cut.

## Reproduce the three edits

[Claude 3D Builds](https://claude.com/resources/articles/claude-3d-builds) showed an LED display case on 21 December 2026. Its [guide](https://support.claude.com/en/articles/19151300-get-started-with-claude-3d-builds) describes image inputs and pointing to request changes. This experiment adds a dimensional test to an original case. Both columns measure Feta.

```sh
cargo build --locked
python3 -B examples/agents/fit_template.py target/debug/feta --control -o out/trace
python3 -B examples/agents/fit_template.py target/debug/feta -o out/fitted
```

The [client](../examples/agents/fit_template.py) replays fixed briefs headlessly. A connected agent interprets new wording. The [test drawings](../examples/agents/template_cases.py) generate oblique pinhole images and separate wall probes near both faces. The control applies `reverse_image`, scales both axes using known stock dimensions and transplants traced polygons while keeping the display's four approved bores. Each workflow revises its own first result. The sensor uses an offset YZ sketch and reversed image contrast.

| Edit | Drawing probes | Peak GLB error with trace | Peak GLB error with fit | Unchanged parts |
| --- | ---: | ---: | ---: | ---: |
| Beacon, 132 × 42 mm window | 648 | 3.261 mm | 0.0066 mm | 16 |
| New view, resize and move to 128 × 38 mm | 648 | 3.386 mm | 0.0120 mm | 16 |
| Sensor side, one window and five bores | 744 | 1.572 mm | 0.0163 mm | 4 |

At 0.15 mm, 1,200 of 2,040 samples missed tolerance in the control and none missed after fitting. The fit replay uses one extra call per case to compare the standalone proposal with the committed recipe. Each output includes the selection, reference, starting scene, edited scene, GLB, probes and report. These are synthetic results. Verify a real template and the fabrication process before cutting stock.
