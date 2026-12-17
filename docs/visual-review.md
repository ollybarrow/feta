# Trace a visual problem to a part

Use `visual_review` to inspect one shaded orthographic image of an editable Feta scene. A pixel identifies the visible part and its world coordinates. A selected rectangle gives the parts in that area, ranked by visible pixel count. When a feature is hidden, the report names the parts covering it.

The tool runs locally on CPU. The calling agent can examine the image and use the measurements to check its interpretation. Feta makes no model calls or edits during a review.

For smaller replies, use [compact review](agent-context.md#focus-a-visual-check). To test a correction within explicit movement limits, see [visual repair](visual-repair.md).

## Find a covered status light

The [signal meter](../examples/vision/panel.json) has a sliding cover. Use the front view to check whether someone looking at the panel can see the status light. Run from the repository root with a current build of Feta and `jq`.

| Selected area | Cover moved 11 mm | Reference differences |
| --- | --- | --- |
| ![Cyan selection on the cover hiding the light](images/visual-review/before.png) | ![Green light visible to the left of the cover](images/visual-review/after.png) | ![Pink boxes at the old and new positions of the cover](images/visual-review/diff.png) |

```sh
work=$(mktemp -d)
scene=examples/vision/panel.json
feta visual-review "$scene" --view front --size 256 --frame-width-m 0.128 --target 0 0 0 \
  --point 188 184 --region 180 176 16 16 --annotate -o "$work/before.png" > "$work/before.json"
jq '{point,region,issues}' "$work/before.json"
```

The selected pixel belongs to `cover`. All 256 pixels in the rectangle belong to it too. Check the `occluded` issue for `status` and its `primaryBlocker`. Visibility is advisory unless you require the part. To enforce the requirement, add `--require status`. A failing check exits nonzero and still produces a JSON report and any requested PNG. An invalid request returns an error on stderr. The CLI never overwrites an existing image.

Slide the cover 11 mm to the right in a copy. Verify that the same pixel now hits `status`.

```sh
jq '(.parts[] | select(.name=="cover").shape.center[0]) = 41' "$scene" > "$work/open.json"
feta visual-review "$work/open.json" --view front --size 256 --frame-width-m 0.128 --target 0 0 0 \
  --point 188 184 --require status -o "$work/after.png" > "$work/after.json"
jq '{pass,point}' "$work/after.json"
```

## Work with an agent

Call `visual_review` in [MCP](agent-interfaces.md#mcp) with a loaded scene, or pass `scene` inline. In discovery mode use `call_tool`. MCP sends an image block and metadata. JSON Lines returns `pngBase64`. Set `images:false` to get just the report.

With the original panel loaded at revision 1, try the following requests one at a time. Inspect the report before deciding whether to edit. For a different session use its actual revision.

```jsonl
{"op":"visual_review","args":{"ifRevision":1,"view":"front","size":256,"target":[0,0,0],"frameWidthM":0.128,"requiredParts":["status"],"annotate":true}}
{"op":"visual_review","args":{"ifRevision":1,"view":"front","size":256,"target":[0,0,0],"frameWidthM":0.128,"point":[188,184],"region":[180,176,16,16],"images":false}}
{"op":"edit","args":{"ifRevision":1,"name":"cover","changes":{"unit":"mm","shape":{"center":[41,-28,9]}}}}
{"op":"visual_review","args":{"ifRevision":2,"view":"front","size":256,"target":[0,0,0],"frameWidthM":0.128,"requiredParts":["status"],"point":[188,184]}}
```

For repeatable [workflow checks](intelligence-tools.md#operations-and-prerequisites), include the `visual` domain in `plan_design` and pass `inputs.visual` with the desired settings. For example, `{"visual":{"view":"front","requiredParts":["status"]}}` is an inputs object. A failed visual check blocks the final review. Workflows omit images. Use the standalone tool to request a PNG.

## Read the evidence

- **Coordinates** use the returned image at its original size, measured from the top left. X increases right and Y increases down. A `point` is zero-based `[x,y]`. A `region` or bounds array is `[left,top,width,height]`. Use an in-frame, nonempty rectangle. Camera targets, `frameWidthM` and `point.worldM` use metres even for scenes authored in mm.
- **Camera** defaults to `front` at 256 × 256. Choose 64–384 pixels and any [inspection view](vision-tools.md#inspect-an-assembly). Save the returned `view`, `size`, `target` and `frameWidthM` together. Automatic refitting can hide a shift between revisions. Coordinates from a separate preview, full render or resized screenshot can differ.
- **Surface** means the nearest triangle at the pixel centre. Exact depth ties favour scene order. Background picks return null for both part and world position. A part's `pick` gives an actual visible pixel near its bounding box centre, or null when none is visible.
- **Visibility** compares `visiblePixels` to in-frame `projectedPixels`. Each part lists up to eight frontmost blockers ranked by the number of its pixels they cover. Depth order alone cannot establish interference. A zero-pixel projection may be too small or edge-on. Try a tighter frame or another angle using [`inspect_views`](vision-tools.md).
- **Checks** fail on an empty or clipped frame. Each entry in `requiredParts` needs at least `minVisiblePixels` (default 4) and `minVisibleFraction` (default 0.15) in this view. Other visibility issues are advisory. Inspect `pass` even on a successful tool call.
- **Edge contrast** is optional. Set `minEdgeContrast` or `--min-edge-contrast` from 0 to 255. For each pair of parts sharing at least four horizontal or vertical pixel edges, Feta averages the maximum absolute RGB channel difference across those edges. It reports the 16 weakest failing pairs under `contrast.weakPairs`. This is an image check, independent of physical contact.
- **Annotations** use amber for visibility, framing or contrast issues, pink for reference differences and cyan for your selection. Measurements use the unmarked pixels. Start with an unmarked PNG for reference comparisons.

## Compare an aligned reference

Supply `reference.imageBase64` as plain PNG or JPEG base64, or use `--reference FILE`. Match the square resolution and camera exactly. Use the unmarked after-image above to find the closed cover on the original panel. The outline alone stays the same, so enable RGB comparison.

```sh
feta visual-review "$scene" --frame-width-m 0.128 --target 0 0 0 \
  --reference "$work/after.png" --color-tolerance 8 --min-region-pixels 4 \
  --annotate -o "$work/diff.png" > "$work/diff.json"
```

This last check is expected to fail. The silhouette matches exactly (`iou` is 1), but 1,408 foreground pixels changed colour. Read `comparison.regions` to find the two areas outlined in pink.

- The default comparison uses foreground masks. `mode` accepts `auto`, `alpha`, `dark` or `light`, with an optional `threshold` from 0 to 255. Use `alpha` explicitly for fully opaque or blank coverage. For automatic segmentation, see [image inputs](vision-tools.md#trace-a-photo-sketch-or-technical-drawing).
- `missing` pixels occur only in the reference and have no visible model owner. `extra` pixels occur only in the scene. Set `colorTolerance` from 0 to 255 to detect `appearance` differences when any RGB channel differs by more than this amount on shared foreground. Use equivalent lighting and shading.
- Feta groups differences of each kind by horizontal or vertical adjacency. Any region meeting `minRegionPixels` (default 1) fails the comparison. The report keeps the 16 largest qualifying regions with up to eight owners each. Raw pixel totals and silhouette intersection over union include smaller differences.

This diagnostic uses opaque geometry, base and vertex colours and simple directional shading. Check textures, material transparency and final illumination with a [render](rendering.md). Visual review cannot certify mechanical fit or safety.
