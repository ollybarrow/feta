# Fit a curved part from calibrated views

> Bend this sun visor to match the two calibrated views. Keep the display, case and mounting posts fixed.

An agent can use `fit_surface_views` to recover an editable spline surface directly from images of isolated dots. For other images the agent can supply corresponding pixel grids. It needs camera calibration, scale and reliable correspondences. It cannot infer those from a single ordinary photograph.

## Try a stereo pair

Search [MCP discovery](agent-interfaces.md#mcp) for `calibrated stereo`. The arguments below describe two parallel cameras 40 mm apart. Both see the centre column closer to the cameras than the side edges. The extra point on the crown checks the result independently.

```json
{
  "name": "Hood", "unit": "mm", "tolerance": 0.2, "flip": true,
  "views": [
    {
      "eye": [-20,0,100], "target": [-20,0,0], "up": [0,1,0],
      "focalPx": 100, "principalPx": [60,50],
      "pixels": [[[60,40],[85,37.5],[100,40]],[[60,60],[85,62.5],[100,60]]]
    },
    {
      "eye": [20,0,100], "target": [20,0,0], "up": [0,1,0],
      "focalPx": 100, "principalPx": [60,50],
      "pixels": [[[20,40],[35,37.5],[60,40]],[[20,60],[35,62.5],[60,60]]]
    }
  ],
  "checkpoints": [[0,0,20]]
}
```

The standalone tool leaves the session untouched. Require `pass` before using `put` with the returned metre part and `ifRevision`. For an existing assembly, bind the pick to the source and revision. Use a [recipe generator](assembly-recipes.md) with the selected name and `replace: true`. This preserves its finish. Lock all other names. [Preview the transaction](guarded-edits.md), verify the changed names and replay with the original revision. Read `triangulation` in the standalone `report` or in each recipe step's `measurements`.

## Match the camera and grid

* Use 2–8 undistorted, square-pixel pinhole views. Give camera `eye` and `target`, surface tolerance and checkpoints in the same [unit](units.md), metres by default. Supply a world `up` vector independent of the sight line. Right is forward crossed with up. Image rows increase downward.
* Supply focal length in pixels and the optical centre `principalPx` measured from the top left corner. The first pixel centre is (0.5, 0.5). Subtract the crop origin from the principal point, even if it falls outside the crop. Scale focal length and principal coordinates when resizing.
* For each view choose **one** input. `pixels` is a rectangular grid of [x, y] positions. Alternatively, `markers` takes `imageBase64` (PNG or JPEG), `rows` and `columns`. Optional `mode` is `auto`, `dark`, `light` or `alpha` with an optional integer `threshold` from 0 to 255. Keep a clear border, one isolated mark per station, and at most 4,194,304 pixels per image. Diagonal neighbours belong to one dot. Feta uses the centre of the thresholded area.
* The default marker `order` is `rows`. Each horizontal band must separate cleanly from the next, with disjoint marks from left to right. For vertically separated marks in disjoint columns choose `columns`. Both yield the same top-to-bottom, left-to-right grid. Use the same physical stations at the same grid indices, 2–64 per dimension. Ordered inputs require complete grids.
* For [tilted or partially visible grids](partial-views.md) use `epipolar` on secondary images. Keep the first grid complete and ordered. Every station must appear in at least two cameras. Use matched `pixels` for complete views with known correspondence.

## Judge the fit

Feta estimates each point by minimising summed squared distances to the camera lines. Each point must be in front of every camera that observes it. At each point at least one pair must subtend `minAngleDeg` (default 5°, range 1–90°), folding nearly opposite rays back towards zero. The report gives the smallest of these best angles. Each point must project back within `maxReprojectionPx` (default 0.75, range 0–10) of every observation. The report gives peak and RMS errors in pixels and the zero-based worst view, row and column.

The [surface fitter](spline-surfaces.md) then checks recovered XYZ samples and optional independent checkpoints against native and decoded Packed triangles. The same knot, winding and control limits apply. A low pixel residual alone cannot establish scale or rule out consistent mistakes. Verify the GLB against separate measurements. For fabrication, [add a wall](thicken.md) and check mounting details and clearance.

## Replay the two revisions

The [compact MCP example](../examples/agents/fit_surface_views.py) binds two fixed plain-language requests to picked parts, revisions and source hashes. It exercises the handoff from an agent that has interpreted those requests. It includes no general text parser. [Synthetic surveys](../examples/agents/stereo_survey.py) project 5 × 5 stations per part into pairs of 2048 × 320 PNG crops. Both paths see the same images. The [previous-main control](../examples/agents/stereo_control.py) segments and triangulates the parallel cameras in Python before calling `fit_surface`.

```sh
python3 examples/agents/fit_surface_views.py target/debug/feta --control -o /tmp/client-grid
python3 examples/agents/fit_surface_views.py target/debug/feta -o /tmp/native-grid
python3 examples/agents/intake_views.py target/debug/feta /tmp/native-grid/caldera
python3 examples/agents/stereo_mismatch.py target/debug/feta --control
python3 examples/agents/stereo_mismatch.py target/debug/feta
```

Use Python 3.10+ with Pillow and fresh output directories. Peak errors below are distances from independent, unrounded points to the reopened GLB, in mm. The tolerance is 0.30 mm.

| Revision | Points | Before edit | Control | Native | Locked parts |
| --- | ---: | ---: | ---: | ---: | ---: |
| Eight Caldera vanes | 2,584 | 6.4361 | 0.0904 | 0.0904 | 91 |
| Lumen sun visor | 323 | 13.0573 | 0.1377 | 0.1377 | 17 |

Both fits raised right intake mask IoU from 0.7370 to 0.9980 at the same held-out camera. All locked parts had zero measured drift. The client now supplies images in place of calculating 225 XYZ points. Call counts stayed at 18 for Caldera and 16 for Lumen. The [misregistration test](../examples/agents/stereo_mismatch.py) shifts the right crop by 12 pixels. The control accepted the reconstructed grid and failed all 323 visor checks with a peak error of 0.611 mm. The native generator refused the revision and left both exports byte-identical.

[Claude 3D Builds](https://claude.com/resources/articles/claude-3d-builds) (21 December 2026) describes reference images and shows a wall-mounted display case. The visor and intake tests use original fixtures and compare Feta paths only. [COLMAP's triangulation checks](https://github.com/colmap/colmap/blob/f0c3d9e1beada87da57a9233cbcdc6d3380dc178/src/colmap/estimators/triangulation.cc#L75-L124) provide background on depth, parallax and reprojection.
