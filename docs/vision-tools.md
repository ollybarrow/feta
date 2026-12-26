# Visual inspection and calibrated reconstruction

The `vision` group reads local geometry and inline PNG or JPEG data. These tools leave the current scene and its revision unchanged. Run the examples with `feta serve` or use the same names and arguments in [MCP](agent-interfaces.md#mcp). Use `discover_tools` with a tool name to retrieve the complete schema and a working example.

For a flat stencil photographed at an angle, use [`scene_fit_template`](fit-template.md) in the modelling group. The selected panel supplies both dimensions and the sketch plane.

For a shaded image, individual pixel picks, named blockers and local reference differences, use [visual review](visual-review.md). Use `inspect_views` for a multi-angle visibility survey and a normalised silhouette comparison.

## Inspect an assembly

This example places a small label behind a panel. The first inspection requires the label to be visible from the front. The second includes a rear view.

```jsonl
{"op":"load","args":{"scene":{"version":1,"name":"Panel","parts":[{"name":"panel","shape":{"type":"box","size":[0.12,0.06,0.01]}},{"name":"label","shape":{"type":"box","size":[0.04,0.02,0.002],"center":[0,0,-0.006]}}]}}}
{"op":"inspect_views","args":{"ifRevision":1,"views":["front"],"requiredParts":["label"],"autoCorrect":true}}
{"op":"inspect_views","args":{"ifRevision":1,"views":["front","rear"],"requiredParts":["label"],"images":true}}
```

The front view reports zero visible pixels for the label. `pass` remains false for the original request. The optional `proposal.report` shows whether refitting the camera and adding angles reveals it. To enforce visibility from a particular angle, request only that angle and inspect the original verdict. Extra views cannot establish that the label is correctly placed.

- **Inputs.** Supply an optional `scene` in metres or use the active scene. The default orthographic views are `front` (+Z), `side` (+X), `top` (+Y) and `iso` (+X,+Y,+Z). Also available are `rear`, `left` and `bottom`. Each view fits the projected bounds by default. To test one fixed framing, set `frameWidthM` and a world-space XYZ `target`.
- **Pixel evidence.** A depth buffer resolves the nearest triangle at each pixel centre, treating all surfaces as opaque. Each part's `projectedPixels` counts its own in-frame coverage before occlusion. `visiblePixels` counts its nearest hits. `visibleFraction` divides the latter by the former and reports zero for unsampled parts. Exact depth ties favour the first part. Transparent materials, lighting and subpixel gaps require a separate [render](rendering.md).
- **Gates.** Each `requiredParts` entry must occupy at least one visible pixel and meet `minVisibleFraction` in at least one requested view. The default is 0.15. Unlisted internal parts can remain hidden. Empty or clipped views and margins below `minMarginPx` fail. Default margin is one pixel. Inspect at 64–384 pixels per side, default 128. Increase `size` for small features. An aggregate raster work limit protects the process from pathological triangle overdraw.
- **Diagnostics.** Set `images` for a transparent part-ID PNG in each view's `imageBase64` field and a matching `rgb` on each part. These diagnostic images can also serve as alpha-mask references.

### Check against a reference

Add `references`, one entry per angle to check. Use an image with an isolated, contrasting foreground in the matching view. Each entry takes `view`, `imageBase64` and optionally `mode`, `threshold`, `crop`, `widthMm` and `minIoU`. Try this calibrated 16 × 4 pixel rectangular silhouette against the panel's front view.

```jsonl
{"op":"inspect_views","args":{"views":["front"],"autoCorrect":true,"references":[{"view":"front","imageBase64":"iVBORw0KGgoAAAANSUhEUgAAABQAAAAIAQAAAADR5uJAAAAAHElEQVR4nGP8z/CRiYGBgeEAgwETAwMDDDNCxQFb9ATdeWkhCQAAAABJRU5ErkJggg==","widthMm":120,"minIoU":0.9}]}}
```

The comparison centres and fits each silhouette independently while preserving aspect ratio. Intersection over union is shared foreground pixels divided by all pixels belonging to either foreground. It defaults to a minimum of 0.85. `missingPixels` and `extraPixels` refer to this normalised grid. Framing and physical size are separate checks.

If `widthMm` is provided, the image must have a clear border. The known foreground width and image aspect give two physical extents for the selected projection, with one reference pixel of tolerance. Calibration is unavailable for `iso`. The example expects a height of 30 mm. `autoCorrect` can propose a resized copy of the assembly using [scene_resize](modelling-tools.md). The proposal includes the scene, any baked parts and the rechecked report. Review geometry, fit, wall thickness and clearances before adopting it with `load` and the original `ifRevision`.

## Trace a photo, sketch or technical drawing

Use square pixels, a near-orthographic front view, contrasting background and a measured **overall object width** in mm. Exclude dimensions, leaders, shadows and unrelated marks with `crop` as `[left, top, width, height]` in pixels. Supply plain base64 without a data URL prefix. For a single silhouette provide `thicknessMm`. For two views supply a separate top projection of the same object, sharing the same left and right physical extremes.

```jsonl
{"op":"reverse_image","args":{"imageBase64":"iVBORw0KGgoAAAANSUhEUgAAABQAAAAOAQAAAAAHvwFdAAAAJ0lEQVR4nGP8z/CRiYGBgeEAgwETAwMDBH9gQLAZGJgYBOBsRqh6AMPsBem7maFhAAAAAElFTkSuQmCC","widthMm":32,"thicknessMm":8}}
{"op":"reverse_orthographic","args":{"imageBase64":"iVBORw0KGgoAAAANSUhEUgAAABQAAAAOAQAAAAAHvwFdAAAAJ0lEQVR4nGP8z/CRiYGBgeEAgwETAwMDBH9gQLAZGJgYBOBsRqh6AMPsBem7maFhAAAAAElFTkSuQmCC","widthMm":32,"top":{"imageBase64":"iVBORw0KGgoAAAANSUhEUgAAABQAAAAIAQAAAADR5uJAAAAAHElEQVR4nGP8z/CRiYGBgeEAgwETAwMDDDNCxQFb9ATdeWkhCQAAAABJRU5ErkJggg=="}}}
```

Both examples produce a 32 × 20 × 8 mm plate with a central 8 × 8 mm opening. The front profile has an area of 576 mm² and the solid occupies 4,608 mm³. The editable CAD document centres the bounding box at the origin. Each vertex depends on `width_mm`, `height_mm` or `depth_mm`. Rebuild with [cad_build](cad-tools.md) or pass the design and overrides to `cad_history` before committing to a size.

- `reverse_image` extrudes a front XY sketch along +Z. Hidden cavities and changes in depth cannot be recovered from its silhouette.
- `reverse_orthographic` scales the two views independently to the same X span. The front image points right along +X and up along +Y. The top image points right along +X and down along +Z. Intersecting the extrusions reconstructs the volume consistent with the two silhouettes, subject to contour sampling. Occluded recesses remain unknown. Incompatible projections can give empty or disconnected geometry. Run an Open CASCADE build and inspect the result before use.
- `mode` defaults to `auto`, which uses alpha if any pixel is below 128 opacity. Otherwise the border majority determines whether the object is darker or lighter. Set `dark`, `light` or `alpha` explicitly when needed. `threshold` is 0–255, default 128 for alpha or halfway between the lowest and highest brightness. Dark selects values below the cutoff. Light and alpha select values at or above it.
- `interpretation` defaults to `solid` for filled foregrounds with visible through cutouts. Use `outline` for separate, closed ink strokes. The trace follows the outside of each stroke. Account for ink thickness. Lines that touch at a single corner, nested holes and intersecting contours require cleanup. The algorithm follows the largest outer contour. Inspect `ignoredLoops` and `touchesBorder` before trusting a measurement.
- `simplifyPx` sets the maximum deviation for line simplification (0–4 px, default 0.65). Zero retains pixel stair steps. Curved outlines become polygon segments. Each projection reports `mmPerPixel` and an estimated `edgeUncertaintyMm` of half a pixel plus the simplification tolerance, converted using this scale. This excludes calibration, optical, segmentation and perspective errors.
- Each crop is limited to 4,194,304 pixels. Keep at most 32,768 raw boundary edges, 256 loops, 32 selected cutouts, 1,024 vertices per simplified contour and 2,048 vertices per projection. Crop or resample noisy images first. The normal 8 MiB request limit applies to the entire message.
