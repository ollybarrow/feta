# Set the gap between two parts

In **Build station → Measure**, pick a point on the fixed part A and a point on the part B you want to move. Choose **Move B → Surface gap**. Feta finds the closest points anywhere on the two meshes. Those points can move as the gap changes, even across different faces. The original picks still identify the parts and anchor the edit.

## Try the rail

Build Feta and open a new offline viewer for the [index rail](../examples/disassembly/rail.json).

```sh
cargo build --locked
feta="$PWD/target/debug/feta"
"$feta" visualize examples/disassembly/rail.json -o rail.html
```

1. Open `rail.html`, choose **Z** for the front view, then **Measure** with **Snap** on.
2. Pick the top right corner of **Stop** and the bottom left corner of **Slider**. The diagonal between those picks is 62.129 mm.
3. Choose **Move B → Surface gap**. The line now marks the 52 mm minimum separation. Leave **X** selected. Enter **70** and press **Enter** or choose **Set gap**.
4. Toggle **Before** and **Preview**. The slider moves 18 mm to the right and stays at the same height. Choose **Save scene** for an editable preview and **Save request** for verification. An [XYZ edit](placement.md) clears the gap requirement.

Replay the saved request with Python 3.10 or newer, the original scene and a fresh destination.

```sh
python3 -B examples/agents/set_span.py "$feta" examples/disassembly/rail.json \
  change-request.json --from-preview -o wider
```

Drag the divider in `wider/review.html` across the slider. In `wider/report.json`, read **`surfaceGap.deliveredMm`** for the shortest distance on the reopened `model.glb`. The top-level `deliveredMm` still describes the two picked points.

## What gets checked

The preview works offline. The [client](../examples/agents/set_span.py) uses the signed `placement.targetDeltaMm` and also enforces `placement.surfaceGapMm` when present. Keep the request with the exact source revision. A note alone cannot specify the edit.

The eight calls for [XYZ verification](placement.md#agent-handoff) check the locked definitions, anchors and export. Two more [measure_between](spatial-tools.md) calls check the full pair independently on the edited native meshes (±0.002 mm) and the supplied Packed GLB (±0.1 mm). The report includes both pairs of closest points. The client rejects a mismatch before writing the output directory.

- The target range is 0 to 1,000,000 mm. Choose an axis where the parts' bounding intervals are separate or just touching. Moving farther apart along that axis increases every point-pair distance, so the minimum can be solved by narrowing a bracket. Feta preserves the other offsets and stays on the same side of A. If the bounds touch before reaching the target, try another axis or adjust XYZ.
- The viewer limits the pair to 32,000 triangles combined and caps search work. A difficult pair can be unavailable. The solver aims within 0.0001 mm on the displayed triangles. Tessellation, quantisation and manufacturing tolerances affect the physical result.
- This measures two surfaces at the final pose. Zero can mean contact or intersection. A positive distance can occur inside a closed solid. Check neighbours and containment with `detect_interference` and check the travel path separately.

## Reproduce the intake edit

Run the [intake benchmark](viewer-measure.md#reproduce-the-pick-comparison) with `--caldera`. It saves the 20 mm gap preview and request for **Duct vane 1 R** and **Duct vane 2 R** in addition to the point-spacing example.

```sh
python3 -B examples/agents/set_span.py "$feta" out/fitted/caldera/scene.json \
  intake-marks/gap-request.json --from-preview -o intake-gap
"$feta" build intake-marks/gap-scene.json -o gap-preview.glb
cmp gap-preview.glb intake-gap/model.glb
```

For a control, use the same marks and set **XYZ → Y** to 43 mm (23 mm nominal height plus the 20 mm opening). Compare the minimum with `measure_between` on the two revised scenes. The vanes slope, so the nominal height is only an estimate.

| Placement | Y between picks | Minimum on native meshes | Other parts held fixed |
| --- | ---: | ---: | ---: |
| Original | 37.150 mm | 13.977 mm | — |
| XYZ using nominal height | 43.000 mm | 19.821 mm | 98 |
| Surface gap | 43.179 mm | 20.000 mm | 98 |

Changing the gap on one side also affects the next opening. A separate `measure_between` on **Duct vane 2 R** and **Duct vane 3 R** gives 13.963 mm before the edit and 7.941 mm afterwards. Include a check for that pair if it has its own tolerance. To give all three openings the same clearance instead, use [Equal gaps](equal-gaps.md).

The [browser regression](../tests/disassembly/gap_browser.py) exercises touch, mouse and keyboard. The [replay test](../tests/disassembly/verified_gap.py) covers contact and inconsistent requests. Both scripts take the Feta binary as their only argument.

The offline search follows the bounding-volume pruning approach in [three-mesh-bvh](https://github.com/gkjohnson/three-mesh-bvh/blob/v0.10.1/src/core/cast/closestPointToGeometry.template.js). It builds a tree for each selected mesh once, shifts B during the search and tests triangles in the remaining candidate pairs.
