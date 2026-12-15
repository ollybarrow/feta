# Cable trays

A tray adds an open U-shaped channel to a [wiring plan](wiring.md). The [three-wire example](../examples/wiring/trays.json) drops three wires from two elevated connectors into a 70 mm channel. Each wire has a 2 mm outside diameter and the plan requires 1 mm of clearance.

```sh
mkdir -p out
feta wiring check examples/wiring/trays.json
feta wiring build examples/wiring/trays.json -o out/trays
```

Inspect `out/trays/model.glb` for the assembled harness. The tray appears as one stock item in `bom.csv`. Its floor and two sides are separate editable boxes in `scene.json`. The clearance checker tests each box independently, leaving the top and both ends open.

## Place the tray

Add a `trays` array to the plan. Each entry describes one straight length.

```json
{
  "name": "Channel",
  "start_mm": [-35, 0, 0],
  "end_mm": [35, 0, 0],
  "up": [0, 1, 0],
  "width_mm": 16,
  "height_mm": 10,
  "wall_mm": 1,
  "color": "#97A9BC"
}
```

- `start_mm` and `end_mm` locate the centres of the outer end rectangles. Change exactly one coordinate to run along X, Y or Z. The axis restriction keeps the clearance boxes accurate.
- Optional `up` points out of the open top along a perpendicular world axis. It defaults to +Y, or +Z for vertical runs. Use a negative direction to flip the tray.
- `width_mm` and `height_mm` are outside dimensions. `wall_mm` applies to the floor and both sides. Leave at least 0.1 mm of clear width and depth. Optional `color` is a six-digit hex value.
- Each tray needs a unique wiring name. Up to 128 trays fit the plan format. Each uses three of the scene's 512 parts.

## Route through the channel

In the example the inside width is 14 mm and the depth is 9 mm. The floor surface lies at Y = −4 mm and the inner walls at Z = ±7 mm. The middle wire uses `"via_mm": [[-39,-1,0],[39,-1,0]]`. Its guides extend 4 mm beyond each end so the rounded bends finish outside the tray. The other wires use the same guides with Z offsets of ±4 mm.

[Automatic routing](autorouting.md) avoids tray walls and can take a shorter route outside the channel. Use explicit guides when a wire must follow the tray. Check the resolved dimensions in `report.json` under `trays`, then review clearance warnings. Check mounting space and support separately.
