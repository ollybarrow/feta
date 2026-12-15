# PCB connectivity and clearance checks

The board report includes `pass`, `violation_count`, `warnings` and `nets`. A board passes when the checker finds no violations. Each net lists its `pads` as `reference.pin` labels, the physically connected pad `groups`, and the number of track islands without pads in `isolated_copper`.

## Reading the report

- **Open net** — Pads with the same net name must share a continuous copper path. Two groups such as `[["J1.1", "R1.1"], ["J2.1"]]` mean that J2 pin 1 still needs a connection. A single named pad counts as connected.
- **Isolated copper** — Every track island must reach a pad on its net. An isolated island makes `connected` false even if all pads are joined.
- **Short** — Touching copper on different nets fails the check. An empty pad net denotes an unused pin. It stays out of the net list and must remain isolated from other copper, including other unused pins. Check `pass` for shorts even when every net reports `connected`.
- **Clearance** — `clearance_mm` sets the minimum gap between unrelated copper edges on a shared layer, between drilled holes, and between mounting holes and copper. Touching fails even at zero clearance. `edge_clearance_mm` sets the minimum distance from copper and mounting holes to the rectangular board outline.
- **Placement** — Rotated component body rectangles must stay on the board and may touch without overlapping. A negative edge clearance means the feature extends outside the board.

## Geometry and limits

All distances are in millimetres. The checker uses the full trace width with round ends, rotated rectangular, circular and oval pads, and circular drills. Contact includes gaps up to 0.0000001 mm for floating-point rounding. Surface pads live on `F.Cu`. Plated through pads bridge `F.Cu` and `B.Cu`. Tracks crossing on different layers remain independent. Plated pads use their full outer copper shape for contact and spacing, including the centre where a track may end at the drill.

The report includes the first 128 warnings and counts all findings. Dense boards exceeding four million candidate pairs return an error. The checker compares declared two-dimensional body envelopes and copper. It cannot assess vertical fit, solder mask, courtyards, minimum annular ring for a specific process, track stubs already connected to a pad, current capacity or schematic intent. Review footprints and run a final design rule check in KiCad with your fabricator's limits before ordering.
