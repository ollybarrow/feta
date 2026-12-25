# Fit adjustable shelves and move them without recutting

> Fit each shelf on four 5 × 20 mm pins. Place them 37 mm from the front and back. Drill 10 mm into both sides with 0.1 mm radial clearance. Give me another position 32 mm above and below each shelf.

The agent uses the picked side, the assembly revision and the other approved parts to [plan a guarded change](guarded-edits.md). Feta finds the inside faces and derives two pin rows from the actual edges of each shelf. Empty positions are real blind holes with flat floors. Only the installed level receives pins.

## Install the supports

Search [MCP discovery](agent-interfaces.md#mcp) for `shelf pins` and request the `scene_fit_shelf_pins` schema. The standalone tool returns a proposed scene. For a [recipe](model-recipes.md), save the blank stock and lock all existing parts except the two sides. This step fits the bookcase below.

```json
{
  "op": "scene_fit_shelf_pins",
  "args": {
    "parts": ["Side L", "Side R"],
    "fromParts": ["Lower shelf", "Upper shelf"],
    "prefix": "Peg",
    "pinDiameterMm": 5,
    "clearanceMm": 0.1,
    "depthMm": 10,
    "projectionMm": 10,
    "insetMm": 37,
    "offsetsMm": [-32, 0, 32],
    "minWebMm": 3
  }
}
```

- Use two parallel upright box panels and one to four horizontal box shelves in their installed positions. Each box must have a unique thinnest dimension. The sides can face along X or Z. Y is up. Allow a small gap at each shelf end, less than the pin projection. The shelf stays its original size.
- The pin length is `depthMm + projectionMm`. The nominal hole diameter is the pin diameter plus twice the radial clearance. The 64-sided hole surrounds that ideal circle with 0.001 mm rounding allowance. The nominal 5.2 mm hole leaves 8 mm of stock behind a 10 mm cut in an 18 mm panel.
- Supply one to eight distinct vertical offsets including zero, up to 16 combinations of shelf and level. Feta checks edge distances, separation and remaining stock using `minWebMm` (default 2). Leave margin above the minimum because the measured float32 stock can fall just below its nominal thickness. Feta checks each drill path against other parts, including buried fittings. It checks the shelf and support bounding boxes at the requested levels against fixed geometry and the other shelves' possible levels. This conservative check can reject a shaped obstacle even if its empty space could accommodate the shelf.
- The two sides become indexed meshes. Replay on the blank boxes to change the drilling pattern. Pins remain editable turned solids. Reserve new names starting at `Peg 1`. Numbering follows the shelf list, then the lower and higher side coordinates, then the two depth positions in increasing order.

Preview with `dryRun` and apply against the same `ifRevision` on the enclosing transaction. Inspect `shelfPins.bores` on the step report. Each record gives world coordinates `centerMm` on the inside face and `floorMm` at the bottom, plus the associated shelf, panel, height offset and installed pin name or null. Feta checks the walls, floor and outside face on native meshes and the reopened Packed GLB. Occupied holes include measured radial clearances `gapMm` and `packedGapMm`. The pin must seat within 0.001 mm of the bore floor and touch the shelf within 0.025 mm.

## Respond to a second request

> Move this shelf up 32 mm with its four pins. Use the existing holes. Keep everything else fixed.

Bind the selected shelf to the **fitted** revision. Find the corresponding shelf and `offsetMm` in `shelfPins.adjustments`. The returned `step` moves the shelf and its four pins as one group. Check that selection against the request and use the step in a fresh transaction with every other part locked. Verify the reopened GLB against the shelf underside, all four pin locations and the original bore drawing.

Offsets are relative to the initial installation. For another move, replay the desired level from that installation or calculate the difference between the current and requested levels. A move describes the assembled result. To physically reposition a shelf, unload it and remove it before relocating the pins. The calculation does not simulate removal or establish bearing strength, retention or a safe load. Check the actual hardware fit and account for any drill point beyond the flat floor.

## Reproduce the comparison

The [Claude 3D Builds article](https://claude.com/resources/articles/claude-3d-builds) suggests a 48 × 28 inch two-shelf bookcase. The [original stock and drawings](../examples/agents/shelf_pin_cases.py) extend that brief with adjustable supports. The joint follows the edge offsets and penetration used in [Woodworking for FreeCAD 4.0](https://github.com/dprojects/Woodworking/blob/4.0/Docs/README.md#magicdowels). See also [build123d's flat and pointed hole definitions](https://github.com/build123d/build123d/blob/v0.15.0/src/build123d/objects_part.py#L467-L482).

The [headless MCP replay](../examples/agents/fit_shelf_pins.py) runs installation and revision on the bookcase and a smaller display stand facing along the other horizontal axis. It supplies the agent decisions for the known requests. A connected agent still interprets arbitrary wording. Developers can use Python 3.10 or newer, a local build and two fresh directories.

```sh
python3 -B examples/agents/fit_shelf_pins.py target/debug/feta --control -o out/through
python3 -B examples/agents/fit_shelf_pins.py target/debug/feta -o out/blind
```

The control on Feta `b111e60` uses profile extrusions and individually turned pins. It fits the hardware but cuts through the panels. The existing [insert pockets](fit-pockets.md) require a physical insert in each position and accept eight per panel. The bookcase needs twelve positions per side, eight of them empty.

| Installation | Recipe steps, control → fitted | Compact recipe bytes | Correct blind floors in the reopened GLB |
| --- | ---: | ---: | ---: |
| Two-shelf bookcase | 10 → 1 | 3,523 → 313 | 0 → 24 of 24 |
| Display stand | 6 → 1 | 1,782 → 274 | 0 → 12 of 12 |

Each install took 16 → 15 MCP calls after load, including schema discovery, preview, commit and verification. Both paths already batch their steps into one transaction. The revision took another 17 calls on each path. The improvement is in the agent's recipe and the resulting geometry. The comparison measures Feta on the same requests and makes no timing or Claude performance claim.

Across both installations and their revisions, all 72 floor probes on the fitted GLBs were within 0.00001 mm of the drawing. The other 6,744 wall, pin and shelf samples were within 0.004 mm (0.05 mm tolerance). Both 32 mm moves changed only the intended five parts. Height under the lower shelf of the bookcase went from 203 to 235 mm. These are digital measurements, independent of physical drilling or stock tolerances.
