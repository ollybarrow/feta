# Print a drilling template at actual size

> Match this bezel to all four posts with 0.2 mm extra radius. Give me a full-size drilling template and keep everything else fixed.

Point to the bezel in [Build station](disassembly.md#present-and-edit-a-model) or name it in the request. The connected agent can [transfer the mounting pattern](transfer-holes.md), check the fit and deliver a PDF alongside the editable scene and GLB. If the holes already exist, the agent can use the current revision directly.

## Use the paper layout

1. Check the part, revision, dimensions and viewing side on the sheet. Use the same revision for all pages. A mirrored template is labelled **MIRRORED**.
2. Print on the paper size shown, one PDF page per sheet at **Actual size (100%)**. Disable Fit, poster splitting and double-sided printing.
3. Measure both 50 mm scales on each sheet. Stop if either scale is off or if the printer clipped any marks. Check the spacing against the physical hardware too.
4. For larger panels, arrange the sheets by row and column, starting at the top left. Trim one edge at each join along the line between the matching ticks. Leave the other page intact underneath. Align the ticks and overlapping outlines, then tape the sheets together.
5. Align the outline and existing openings against the panel. Mark only the centres of the crosshairs. A mark repeated in the overlap represents one hole.

The [engineering drawing](drawings.md) fits an A3 sheet automatically. Use its dimension labels for inspection. The drill template keeps the scale fixed and adds sheets when needed. Printer accuracy, drill choice, material strength, fastener fit and clearance behind the panel require separate checks.

## Agent workflow

Search [MCP discovery](agent-interfaces.md#mcp) for “drill template”. Keep all unrelated names in `lockParts` during edits. After checking the transaction and its changed parts, pass the committed revision and target to this read-only operation.

```json
{
  "name": "drill_template",
  "arguments": {"part": "Bezel", "paper": "A4", "ifRevision": 2}
}
```

- `paper` accepts `A4` (default) or `Letter`. Feta chooses portrait or landscape to minimise page count. It allows up to 16 sheets, with 12 mm of shared drawing at each join. The PDF limit is 6 MiB.
- Feta uses the panel's sketch plane. The default direction is front (+Z) for XY, side (+X) for YZ and top (+Y) for XZ. The sign of the extrusion depth does not change the view. For the opposite face, pass `reverse: true` to mirror the layout horizontally. Confirm the mounting side if it is ambiguous.
- Use a native [profile extrusion](profile-extrusion.md) with 1–32 circular through holes. Other contours, including windows and slots, appear as outlines only. The tool checks all circular cuts, including existing ones. It cannot infer bores from imported meshes or blind pockets.
- Each `holes` entry gives the world centre in metres (`centerM`), nominal `diameterMm`, native and Packed open radii in mm and the projected centre `sheetMm` from the lower left of the panel bounds. Add a tile's `offsetMm` for coordinates from the lower left of that page. `stepMm` gives the spacing between adjacent registration lines. Tile numbers start at 1.
- Feta checks the full open radius and 96 wall points per bore on the native panel and a reopened Packed copy of that part. The limit is 0.05 mm. These checks cover the panel alone. Recheck the delivered assembly with [`measure_surface_error`](surface-checks.md), passing the returned `check` plus `glbBase64`. Compare against independent reference dimensions as well.
- Attach the MCP PDF resource or decode `dataBase64` over JSON Lines. Regenerate the template after any edit. Revision numbers are local to a session.

## Reproduce the comparison

Anthropic's [21 December 2026 example](https://claude.com/resources/articles/claude-3d-builds) shows a wall-mounted LED display enclosure. Its [product guide](https://support.claude.com/en/articles/19151300-get-started-with-claude-3d-builds) describes printable templates. This test uses original Feta models and compares two Feta workflows. It measures digital files only.

The [MCP client](../examples/agents/drill_template.py) replays the agent's plan for two fixed requests. It binds each pick to the source and revision, transfers four holes, checks the locked parts, exports and reopens the GLB and retrieves the PDF. The host agent interprets the request in normal use. The example supplies that interpretation.

```sh
cargo build --locked
python3 -B examples/agents/drill_template.py target/debug/feta --control -o out/sections
python3 -B examples/agents/drill_template.py target/debug/feta -o out/templates
```

The control uses `section_view` through the middle of each panel, as on [09d4d11](https://github.com/ollybarrow/feta/commit/09d4d111f5a9fa828e876be702e9095333e18a78). Read the horizontal separation of the leftmost and rightmost bore centres in PDF points and multiply by 25.4/72. For the second A4 landscape sheet, add the 257 mm distance between registration lines.

| Revised part | Required | Fitted A3 section | Full-size PDF | Locked parts | Peak GLB wall error |
| --- | ---: | ---: | ---: | ---: | ---: |
| 160 × 82 mm bezel | 122 mm | 262.30 mm | 122.00 mm on one sheet | 16 | 0.00735 mm |
| 440 × 80 mm backing | 380 mm | 297.09 mm | 380.00 mm on two sheets | 2 | 0.00514 mm |

Each job checks 1,152 independent wall points on the exported GLB. The new workflow adds one call to recheck the template's witnesses on the delivery file. Both PDF operations take one call. The section still needs a separate full-size layout for fabrication.

The scale follows [Adobe's PDF coordinate system](https://opensource.adobe.com/dc-acrobat-sdk-docs/library/interapp/IAC_API_CoordinateSystems.html). See [Adobe's print sizing guidance](https://helpx.adobe.com/acrobat/desktop/print-documents/set-up-and-print-pdfs/page-size.html) and [LibreCAD's tiled printing guide](https://docs.librecad.org/en/latest/guides/completion.html#tiled-printing) for how scaling and margins affect printed sheets.
