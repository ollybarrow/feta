# Flexible wire sleeving

Add a `sleeve` to a wire in a [wiring plan](wiring.md) to route it with a protective outer layer. The sleeve runs from pin to pin along the wire's bends. Each sleeved wire adds a separate hollow mesh to the scene. For a wire named `W1` the new part is named `W1.sleeve`.

Save this plan as `sleeved-lead.json`.

```json
{
  "version": 1,
  "name": "Sleeved signal lead",
  "connectors": [
    {"name": "J1", "kind": "plug", "pins": 1, "at_mm": [-35, 0, 0], "exit": [1, 0, 0], "pitch_mm": 4},
    {"name": "J2", "kind": "socket", "pins": 1, "at_mm": [35, 0, 0], "exit": [-1, 0, 0], "pitch_mm": 4}
  ],
  "wires": [
    {
      "name": "W1",
      "from": "J1.1",
      "to": "J2.1",
      "diameter_mm": 1.4,
      "color": "#C94838",
      "sleeve": {"wall_mm": 0.3, "color": "#304359"}
    }
  ]
}
```

```sh
feta wiring check sleeved-lead.json
feta wiring build sleeved-lead.json -o sleeved-lead
```

Inspect `model.glb` for the sleeve and open `report.json` and `bom.csv` for dimensions and stock estimates. This example uses a 70 mm sleeve with a 1.4 mm bore and a 2 mm outside diameter.

- `diameter_mm` on the wire includes its insulation. Use the measured diameter for a close fit.
- `wall_mm` is the radial thickness of the sleeve, in the range 0.01–10 mm. The outside diameter is the wire diameter plus twice the wall thickness. Routing, clearances and cable ties use this larger diameter. Recheck bend and connector fit when adding a sleeve.
- Sleeve `color` accepts `#RRGGBB` and defaults to `#344359`. The insulated wire retains its own colour.
- Sleeve `length_mm` measures the routed centreline. Wire slack and end allowances apply to the wire cut length. Allow separately for extra sleeve stock, trimming or termination offsets.

The sleeve follows a single wire with a constant circular section. Its inner wall shares the wire's facets, and annular end faces leave the bore open. Check installation clearance, material flexibility and real dimensions against the selected tubing. The model assumes a snug fit and does not simulate compression, heat shrink or a common sleeve around a bundle.
