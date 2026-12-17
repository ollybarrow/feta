# Geometry units

Set `unit` on a version 1 scene to write lengths in `mm`, `cm`, `m` or `in`. Metres are the default. A part may override the scene unit, including for its position in the world. Feta also accepts lowercase singular and plural full names with US or UK spelling, such as `millimetres` and `inches`. Use numbers for dimensions and put the unit beside `parts` or `shape`.

Save this as `scene.json`. The base is 100 × 10 × 60 mm and the pin radius is 0.25 inch.

```json
{
  "version": 1,
  "name": "Fixture",
  "unit": "mm",
  "parts": [
    {"name": "base", "shape": {"type": "box", "size": [100, 10, 60], "center": [0, -5, 0]}},
    {"name": "pin", "unit": "in", "shape": {"type": "ellipsoid", "radii": [0.25, 0.25, 0.25], "center": [0, 0.25, 0]}}
  ]
}
```

Run a [scale check](check-scale.md) against the intended dimensions before building. The check's unit sets the units of the report and target.

```sh
feta units scene.json --part base --unit mm --expected 100 10 60
feta build scene.json -o fixture.glb
```

## Make a partial edit

`load` accepts the scene above. On a fresh connection, the following [JSON Lines](agent-interfaces.md) create the same base and move its centre to −10 mm in Y. For MCP use each `op` as the tool name and its `args` as the arguments.

```jsonl
{"op":"put","args":{"part":{"name":"base","unit":"mm","shape":{"type":"box","size":[100,10,60],"center":[0,-5,0]}}}}
{"op":"edit","args":{"name":"base","changes":{"unit":"cm","shape":{"center":[0,-1,0]}},"ifRevision":1}}
{"op":"inspect","args":{"name":"base"}}
```

Each `put` or `edit` chooses its own input unit and defaults to metres. Include `changes.unit` with a shape patch. Only replacement values are converted. Arrays replace in full. Here the stored size stays `[0.1,0.01,0.06]` metres and the centre becomes `[0,-0.01,0]` metres. The same rules apply inside a transaction.

## How conversion works

- Feta converts geometry once on input. Editable JSON from `inspect`, snapshots and scene exports is in metres and omits `unit`. Reload this JSON unchanged.
- Geometry lengths include centres, origins, offsets, dimensions, radii, loft rings and sections, lathe profiles and mesh positions. The same unit flows through every child of a radial pattern. For a compressed mesh buffer Feta converts the stored float32 positions as well as the pivot and offset.
- Directions, normals, UVs, colours, angles, counts and scale factors are unchanged. Geometry stays right-handed with Y up.
- The unit is local to the scene or part being read. [CAD designs](parametric-cad.md), separate plans, tool arguments and [export formats](exports.md) keep their documented units.
