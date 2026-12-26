# Split an oversized panel for printing

> Split this panel to print flat at full size on a 180 × 130 × 60 mm printer with 5 mm margins. Use dovetails with at least 0.25 mm clearance. Keep every hole and leave everything else fixed.

The agent binds the selected panel to its source revision, then searches [tool discovery](agent-toolkit.md) for `split oversized panel for printing`. Feta chooses the direction, number of sections and seam positions. The approved parts stay in their original assembled poses.

## Propose the split

This standalone MCP request assumes the display example is loaded at revision 1.

```json
{
  "name": "scene_split_panel",
  "arguments": {
    "parts": ["Back"],
    "bedMm": [180, 130, 60],
    "marginMm": 5,
    "keyDepthMm": 8,
    "clearanceMm": 0.25,
    "minWebMm": 3,
    "ifRevision": 1
  }
}
```

- Choose one box with a unique thin axis or one [rectangular profile extrusion](profile-extrusion.md). The latter can have rounded corners, existing through cuts and either extrusion direction.
- Use millimetres for all dimensions. `bedMm` is usable width, depth and build height. The edge inset defaults to 5 mm. Key depth defaults to 8 mm and the web to 3 mm. Specify the minimum clearance normal to each mating face.
- Feta tests both sketch axes. It searches for the fewest parallel strips under its placement rules, up to 16. It tracks reachable seam intervals, then works backwards toward evenly spaced joints. A section must fit flat, possibly turned 90°. A panel already fitting the bed needs no split.
- Feta first reserves the whole joint band around every hole and outer corner. It also tries keys closer to the centre. Where a hole clears both key ends by the required web, only the straight seam needs to pass it. This conservative search can exclude a feasible seam. Two-dimensional grids, diagonal placement and splitting through an opening are outside this operation.

Each seam has two dovetails. Their centres are offset from the panel centreline by a quarter of the width, or a sixth when the closer spacing saves a section. The report gives that distance in `keyOffsetMm`. At 8 mm depth each tail is 10.4 mm wide at the neck and 16 mm at its tip. The socket follows the offset of each sloped face. Feta adds 0.015 mm to the requested clearance and web to allow for mesh rounding. It rejects a gap wide enough to lose engagement. Both native and reopened Packed solids must have a closest gap between the requested value and 0.05 mm over it.

## Deliver and assemble

The proposal returns an editable scene. In `split`, read `axis` and each seam’s `positionMm` as the world coordinate of the tail root. Check `nativeGapMm` and `packedGapMm`. The first section keeps the source name. Subsequent sections append a space and a number, such as `Back 2`. A name conflict stops the edit. The new outlines use polygons retaining the original corner samples. Through cuts keep their native definitions.

1. Put the operation in a [recipe](model-recipes.md) with every other part in `lockParts`. Preview and commit a [guarded transaction](guarded-edits.md) with the reviewed revision. Keep the unsplit seed for future changes. A moved bore can change both the seam positions and the number of parts.
2. Pass the report’s `split.sections` to [`print_plates`](print-plates.md) with the same bed and margin at the committed revision. Export the assembled GLB separately. The print plates contain only the selected sections.
3. Dry-fit a test joint on the intended printer and material. Align the tails above their sockets and lower the next section through the thickness onto a flat surface. Assemble the panel before mounting other parts. The joints register the sections in plane. Provide separate retention against lifting them apart.

This checks geometric fit. Shrinkage, strength, surface finish, retention and access around other hardware require separate assessment.

## Reproduce the comparison

The [Claude 3D Builds example](https://claude.com/resources/articles/claude-3d-builds) shows three rear sections on an LED display. It gives no measured seam clearance. The original Feta benchmark adds a bed limit, six existing bores, a port revision and a sensor with a perpendicular side panel. The approach draws on [Chopper](https://gfx.cs.princeton.edu/pubs/Luo_2012_CPM/), the [PrusaSlicer cut tool](https://help.prusa3d.com/article/cut-tool_1779) and [BOSL2’s dovetail geometry](https://github.com/BelfrySCAD/BOSL2/blob/bf990e7fec3ab2bc402f7766bffdf81d1ad9b79f/joiners.scad#L575-L609).

The [headless MCP client](../examples/agents/split_panel.py) replays a fixed interpretation of the brief. A connected agent handles new wording. Developers can run both paths with fresh directories.

```sh
cargo build --locked
python3 -B examples/agents/split_panel.py target/debug/feta --control -o target/intact
python3 -B examples/agents/split_panel.py target/debug/feta -o target/split
```

The intact parts exceeded the bed in all three cases on main at `7f6f2f4`. Equal thirds would cut both 10 mm ports on the first display. The same split recipe adapted after those ports moved from ±73 mm to ±92 mm.

| Panel | Plates at full size | Bores kept | Seam roots (mm) | Minimum web (mm) | Largest GLB error (mm) |
| --- | ---: | ---: | --- | ---: | ---: |
| 440 mm display back | 3 | 6 | -64.98, 81.02 | 3.023 | 0.00765 |
| Revised display back | 3 | 6 | -77.47, 69.20 | 8.800 | 0.00765 |
| 300 mm sensor side | 2 | 5 | 9.71 | 4.100 | 0.00678 |

Web is the shortest in-plane distance from a bore wall to another boundary in the 3MF. All five joints measured 0.265 mm minimum clearance to three decimal places after reversing plate placement. The GLB checks sampled 1,832 points across bores, joint profiles and outer ends. Locked mesh bounds stayed fixed for all 16 other parts in each display and all four in the sensor.
