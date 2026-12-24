# Move a part between two measured points

Use **Build station → Measure → Move B** to set a signed offset in millimetres. You can try different positions in the offline viewer, compare them with the original and download an editable scene. A separate local MCP client verifies the move and reopens the exported GLB.

If the opening depends on curved or sloping faces, use [Surface gap](surface-gap.md) to set their minimum separation. This adds two verification calls.

## Widen an opening without sliding the part down

Run from the checkout with Python 3.10 or newer and new output paths.

```sh
cargo build --locked
feta="$PWD/target/debug/feta"
"$feta" visualize examples/disassembly/rail.json -o rail.html
```

1. Open `rail.html`. Choose **Z** for the front view, then **Measure**. Leave **Snap** on.
2. Pick the top right corner of the teal **Stop** and the bottom left corner of the orange **Slider**. Look for two vertex marks. The horizontal opening is 52 mm and the second point is 34 mm lower.
3. Choose **Move B**. Set **X** to **70**. Leave Y and Z alone. The slider moves 18 mm right. Its new diagonal span is about 77.82 mm.
4. Switch between **Before** and **Preview**. Choose **Save scene** for an editable preview in metres and **Save request** for verification. Keep both downloads separate from your original files.

To verify, use the original [rail scene](../examples/disassembly/rail.json) and the downloaded request. Adjust the request path if needed.

```sh
python3 -B examples/agents/set_span.py "$feta" examples/disassembly/rail.json \
  change-request.json --from-preview -o wider
```

Open `wider/review.html` and drag the divider across the slider. Inspect `wider/report.json` for `deliveredDeltaMm` and `lockedParts`. The directory also contains a translation recipe, the revised scene, endpoint checks and `model.glb`.

## Controls

- A stays fixed. B must be a different part at a distinct point. The fields show **B minus A** in world axes. Untouched components keep their full precision. **Align points** sets all three to zero.
- Drag a coloured handle to adjust one axis in 0.1 mm increments. Hold **Shift** for 1 mm increments. Drag elsewhere to orbit. Rotate to reveal a foreshortened axis or enter a value directly.
- For [keyboard picking](viewer-measure.md#pick-the-right-reference), focus the canvas, press **M** and use arrows and **Enter**. Tab to **Move B** and the number fields. Press **Enter** to return to the canvas.
- Reset restores the starting offsets. **Escape** returns to the original marks. Leaving Measure or switching stations discards the preview. Open the saved scene in a new viewer to continue editing.

The editor translates one part. It preserves the shape definition, including local profiles and holes. It does not resize, rotate or constrain parts. A coincident point pair can leave the solids overlapping. Check collisions, mating surfaces and clearances separately.

## Agent handoff

The [client](../examples/agents/set_span.py) reads the unrounded `measurement` and `placement.targetDeltaMm` from the request. It requires three finite components within ±1,000,000 mm. For a straight-line distance along the original diagonal, use [Change B and --distance-mm](viewer-measure.md) instead. Neither mode executes the note.

The preview makes zero MCP calls. XYZ verification takes eight calls, including a single guarded [recipe](model-recipes.md) transaction. The client compares all other part definitions, verifies both endpoints before and after, then matches the reopened GLB against the Packed result. Each anchor must be within 0.001 mm on native geometry and 0.05 mm on Packed geometry. Vector error limits are 0.002 and 0.1 mm respectively. A stale revision with the same names and both points still on the surfaces can pass. Always pair a request with its original scene.

## Reproduce the edit on Caldera

Run the [intake benchmark](viewer-measure.md#reproduce-the-pick-comparison) with `--caldera`. It also saves a preview and a request for 40 mm vertical separation between corresponding corners on the first two right intake vanes. This is a design change after calibration.

```sh
python3 -B examples/agents/set_span.py "$feta" out/fitted/caldera/scene.json \
  intake-marks/position-request.json --from-preview -o vertical
"$feta" build intake-marks/position.json -o preview.glb
cmp preview.glb vertical/model.glb
```

For the same picks, compare the signed component of the delivered vector in each mode. The [previous client](https://github.com/ollybarrow/feta/blob/12e6342f57ff56cca73eec89424a0bf89a669ca4/examples/agents/set_span.py) sets the diagonal length correctly. That operation also changes other nonzero components.

| Requested component | Setting the diagonal to that number | Setting the axis in Move B | Fixed parts |
| --- | ---: | ---: | ---: |
| Rail X = 70 mm | 58.58787 mm | 70.00000 mm | 2 |
| Caldera Y = 40 mm | 39.57709 mm | 40.00000 mm | 98 |

Run the [browser regression](../tests/disassembly/placement_browser.py) with `python3 -B tests/disassembly/placement_browser.py "$feta"` and Playwright Chromium. It tests mouse and touch drags, editing, cancellation and agreement between the downloaded scene and the verified GLB.

The controls draw on [Onshape XYZ translation](https://cad.onshape.com/help/Content/transform.htm) and [Three.js world-axis handles and snapping](https://github.com/mrdoob/three.js/blob/r188/examples/jsm/controls/TransformControls.js). Feta projects its own world axes into the offline viewer and anchors the target to a picked point.
