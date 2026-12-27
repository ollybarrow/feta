# Fit a surface when some dots are hidden

> Bend this visor to match all three calibrated views. Two have hidden dots. Leave the display, case and mounting posts fixed.

Search [MCP discovery](agent-interfaces.md#mcp) for `occluded markers`. The agent can give `fit_surface_views` one complete reference and several partial images. The cameras can have different rolls and see different subsets of dots. Feta works out the correspondence and returns an editable spline.

## Capture enough of the surface

1. Use [calibrated views](fit-surface-views.md) with isolated dots and a clear border. Give the first camera a complete, ordered `pixels` grid or a marker image in `rows` or `columns` order. This sets the surface orientation.
2. Set `markers.order` to `epipolar` on each unordered image. Keep the **full** grid dimensions. For example, a 5 × 5 grid with a hidden column still has five columns. Omit hidden dots from the image. Each image must have at least one dot and each station must be visible from at least two viewpoints.
3. Choose camera positions that separate the possible matches. If the baseline runs along a grid row, several dots may lie on the same epipolar line. Move a camera above or below the row. Rolling the camera in place cannot resolve this ambiguity.

Here the agent has four ordered corners and two small PNGs. Each PNG shows a different diagonal of a 20 × 16 mm lid. The cameras are rolled in opposite directions.

```json
{
  "name":"lid", "unit":"mm", "tolerance":0.01, "flip":true,
  "views":[
    {
      "eye":[0,0,100], "target":[0,0,0], "up":[0,1,0],
      "focalPx":100, "principalPx":[50.5,50.5],
      "pixels":[[[40.5,42.5],[60.5,42.5]],[[40.5,58.5],[60.5,58.5]]]
    },
    {
      "eye":[20,8,100], "target":[20,8,0], "up":[-1,0,0],
      "focalPx":100, "principalPx":[50.5,50.5],
      "markers":{"rows":2, "columns":2, "order":"epipolar",
        "imageBase64":"iVBORw0KGgoAAAANSUhEUgAAAGQAAABkAQAAAABYmaj5AAAAJ0lEQVR42mP8z4AAH5kYkMEoj+EBhGIcDSVk3gMYbzRcRnmjPHJ4ANtHCFZaKlHBAAAAAElFTkSuQmCC"}
    },
    {
      "eye":[-20,8,100], "target":[-20,8,0], "up":[1,0,0],
      "focalPx":100, "principalPx":[50.5,50.5],
      "markers":{"rows":2, "columns":2, "order":"epipolar",
        "imageBase64":"iVBORw0KGgoAAAANSUhEUgAAAGQAAABkAQAAAABYmaj5AAAAJklEQVR42mP8z4AAH5kYkMEoj+EBhGIcDSV03oPRcBnljfLI5QEA18cIVuKdfDcAAAAASUVORK5CYII="}
    }
  ],
  "checkpoints":[[0,0,0]]
}
```

## Check the evidence

Read `report.triangulation.correspondence` when using epipolar matching. Here `matchedPerView` is `[4,2,2]`, `observations` is 8 and `minViewsPerPoint` is 2. RMS reprojection error counts only actual observations. In a [recipe](assembly-recipes.md), inspect the step's `measurements.triangulation`. Check the pick and scene revision, lock the other names and [preview the transaction](guarded-edits.md) before committing.

Feta compares sight lines around the line joining the two cameras. The allowed angular ranges include `maxReprojectionPx` of uncertainty in both images. Each secondary image must admit a unique one-to-one assignment of all its visible dots to reference stations. Matching stops near an epipole, above 262,144 candidate pairs per image or when a choice remains ambiguous. A third image can supply missing coverage but cannot break a tie in another image.

Feta triangulates only the available rays and checks depth, parallax and reprojection. Keep the images free of stray marks. A spurious dot in a geometrically plausible position can still be mistaken for a missing one. Use independent measurements on the final GLB.

## Reproduce the revisions

The [headless example](../examples/agents/partial_views.py) uses Python 3.10+, Pillow and fresh output paths. It binds each scripted brief to a selected part and revision. Each part gets three synthetic images with 25, 20 and 20 visible dots. No visibility mask or 3D points enter the fit.

```sh
cargo build --locked
python3 -B examples/agents/partial_views.py target/debug/feta --control -o out/ordered
python3 -B examples/agents/partial_views.py target/debug/feta -o out/partial
python3 -B examples/agents/intake_views.py target/debug/feta out/partial/caldera
```

The ordered control rejected all nine parts and left the exports untouched. With the same images, Feta matched all 360 secondary dots to 225 reference stations. Peak distances below use independent points between stations on the reopened GLBs. The target was 0.30 mm.

| Revision | Probes | Original peak | Fitted peak | Locked parts |
| --- | ---: | ---: | ---: | ---: |
| Eight Caldera intake vanes | 2,584 | 6.436 mm | 0.094 mm | 91 |
| Lumen display visor | 323 | 13.057 mm | 0.121 mm | 17 |

The right intake mask's intersection over union rose from 0.7370 to 0.9982 in a held-out three-quarter view. All locked parts had zero measured drift. The complete jobs used 18 and 16 MCP calls respectively, including discovery and checks.

[Claude 3D Builds](https://claude.com/resources/articles/claude-3d-builds) showed a display enclosure on 21 December 2026. Its [guide](https://support.claude.com/en/articles/19151300-get-started-with-claude-3d-builds) describes supplying photos and measurements and pointing to a change. The figures here compare Feta paths on original calibrated fixtures. See also [COLMAP's parallax and reprojection checks](https://github.com/colmap/colmap/blob/61bdabe4a2bec20f19b7b9b6b2cf5102f13ba4e8/src/colmap/estimators/triangulation.cc#L90-L174).
