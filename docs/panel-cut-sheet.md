# Cut a case from one sheet

> Match this back to all four posts with 0.2 mm extra radius. Keep everything else fixed and lay out all six case panels on one 360 × 180 mm sheet.

The agent can pick up a named part and revision from [Build station](disassembly.md#present-and-edit-a-model), [transfer the mounting pattern](transfer-holes.md) with the other parts locked, then deliver the assembly and a full-size DXF. The side panels stay upright in the model. Only the drawing lays them flat.

## From a committed revision to a DXF

Use [MCP discovery](agent-interfaces.md#mcp) with the query `cut sheet`. After checking the revised GLB and the locked parts, use the same revision for this read-only call.

```json
{
  "name": "panel_cut_sheet",
  "arguments": {
    "parts": ["Back", "Bezel", "Top", "Bottom", "Left", "Right"],
    "sheetMm": [360, 180],
    "marginMm": 5,
    "gapMm": 3,
    "allowRotate": true,
    "ifRevision": 2
  }
}
```

- Select 1–64 distinct panels of the same thickness and compatible stock. Feta checks thickness within 0.000001 mm. The agent must confirm material, grain and which face is up. Separate different stock into different calls.
- [Profile extrusions](profile-extrusion.md) keep their outer profile and all through cuts. A plain box uses its unique shortest dimension as thickness. Arbitrary meshes and blind pockets are unsupported. The limit is 65,536 contour vertices per sheet.
- `sheetMm` gives width and height. The defaults reserve 5 mm around the stock and 3 mm between finished panel bounds. Both values must be nonnegative. Leave enough space for the actual cutter. Rotation defaults off. Enable it only if a quarter turn is acceptable.
- Feta tries the original orientations first for each ordering. It uses a [MaxRects](https://github.com/juj/RectangleBinPack) short-side fit on bounding rectangles, sorted by area and then retried by longest side. It checks every pair for spacing. A failed layout means this search found no fit. Irregular parts may fit more tightly by interlocking. No partial file is returned.

## Read the result

Decode the embedded MCP resource (`image/vnd.dxf`) and save it alongside the structured report. In JSON Lines, decode `dataBase64`. Use the sheet at **1:1 in millimetres**.

- The DXF contains closed [LWPOLYLINE](https://help.autodesk.com/cloudhelp/2025/ENU/AutoCAD-DXF/files/GUID-748FC305-F3F2-4F74-825A-61F04D757A50.htm) entities. All `CUT_INNER` openings precede all `CUT_OUTER` boundaries. Within each layer, follow the order of `placements`, taking `holes` inner loops and one outer loop per part. There are no labels or stock borders in the cutting geometry.
- Each `plane` lists the positive world axes used as right and up, independent of extrusion direction. To locate a point, subtract `sourceMinMm` in that plane. For a 90° turn, map the resulting pair to `[sizeMm[0] - y, x]`. Add `originMm`, the lower-left corner of the placed bounds. `sizeMm` is the placed width and height. No part is mirrored.
- `utilization` is total retained area divided by sheet area, excluding holes from the retained area. `maxErrorMm` measures the largest endpoint deviation from the sampled design across both caps of every native panel and its reopened Packed copy. A missing wall edge or error above 0.05 mm stops delivery. `maxChordErrorMm` reports how far a straight segment cuts inside the intended arc at its midpoint. If that error exceeds 0.05 mm, the agent must tighten the profile tolerance and rebuild. Check critical holes independently against the drawing and the assembled export.
- **Apply kerf compensation in CAM.** These are nominal contours. Confirm import units, scale, cutter access, layer order, margins and fit on scrap before cutting. For a repeated rectangle with round holes and a known kerf, [laser_cut_plan](production-tools.md) estimates a compensated grid and cutting time.

## Reproduce the two jobs

The [headless example](../examples/agents/cut_sheet.py) uses [original case and rail designs](../examples/agents/sheet_cases.py). It replays the agent's plan for each plain-language request over compact MCP. Run it in fresh output directories from the repository root.

```sh
python3 -B examples/agents/cut_sheet.py target/debug/feta --control -o out/grid
python3 -B examples/agents/cut_sheet.py target/debug/feta -o out/sheets
```

The control gives the grid planner each compatible panel's dimensions and round holes separately. The display case also needs a window, nine vents and a connector opening. The offset rails need a rounded backing rotated on the stock. Compare the planned parts, whole-job calls and measurements in each `comparison.json`. Open `model.glb` and check `sheet.dxf` with `sheet.json`. The example checks the revised bores in both files and requires the GLB to remain byte-identical across layout.

With the same edit and verification steps, the grid planner on `1890e70` produced separate plans for each representable rectangle. The new call produced one sheet per assembly. Call counts include discovery, the guarded revision, measurements and exports.

| Job | Grid coverage | Sheet coverage | Whole-job calls, grid → sheet | Closed DXF paths |
| --- | --- | --- | --- | --- |
| Pulse display | 3 of 6 | 6 of 6 | 21 → 19 | 21 |
| Offset rails | 2 of 3 | 3 of 3 | 20 → 19 | 11 |

Across both jobs the revised bore radii were within 0.008 mm at DXF chord endpoints and midpoints. All 24 locked parts stayed fixed in the reopened models. These are digital checks. The material and cutting process still affect the physical result.
