# Design, mount and wire a PCB

The [Beacon example](../examples/electronics/board.json) is a 64 × 38 mm power indicator. Its two headers share supply and return rails, a resistor feeds the LED, and a capacitor bridges the rails. Copper on the back crosses the front without connecting. The plated header pads join the two layers.

![Beacon in the offline board viewer](images/beacon.png)

## Run the example

From the checkout, build with `cargo build --release --locked`. Each build needs a new destination. The commands work offline without an installed PCB editor.

```sh
export PATH="$PWD/target/release:$PATH"
mkdir -p out
E=examples/electronics
feta electronics catalog
feta electronics check "$E/board.json"
feta electronics "$E/board.json" --scene "$E/base.json" -o out/board
feta assembly out/board/scene.json "$E/assembly.json" -o out/mounted
feta tolerance out/mounted/scene.json "$E/tolerance.json" -o out/fit
feta wiring "$E/wiring.json" --scene out/fit/scene.json -o out/wired
```

1. Open **`out/board/board.html`**. Click a pad to highlight the entire net. Hide the front copper to see the return path. Switch to **Schematic** for a printable block diagram. Net labels express intended connections. Consult **Checks** for actual copper continuity.
2. Inspect **`out/mounted/exploded.glb`** and **`instructions.md`**. The [mate plan](../examples/electronics/assembly.json) centres the board on the plate and seats its bottom face on a standoff. The whole board moves together. For a new design, copy `groups.json` into the plan's `groups` field. See [assembly constraints](assembly.md).
3. Read **`out/fit/tolerances.csv`**. The [tolerance plan](../examples/electronics/tolerance.json) checks M3 clearance and a worst-case height of 7.45–7.75 mm above the plate. The mounting drill is a specified 3.2 mm nominal size. Update it when changing the drill in the PCB plan. The board thickness and standoff dimensions come from the scene. See [tolerances](tolerance.md).
4. Open **`out/wired/model.glb`**. Both wires detour around the guard. The return lead has a protective sleeve. In the [wiring plan](../examples/electronics/wiring.json), disable `auto_route` to reproduce the obstruction. See [automatic routing](autorouting.md) and the [harness guide](wiring.md).

Use `feta electronics board.json -o my-board` without `--scene` to build just the board. Substitute a supported `.kicad_pcb` for the JSON input to [import a KiCad board](kicad.md). The board is added to a copy of any source scene. Reserve the generated part names, including `PCB`, `PCB F.Cu`, `PCB B.Cu`, each component reference and its ` pads` and ` contacts` suffixes.

## Write a board plan

The origin is the top left when looking down at the front. X points right, Y points down. Positive component rotations turn counterclockwise about the body centre. A point `[x,y]` maps to the Feta scene's `[x,height,y]` in millimetres before conversion to metres. The substrate top is at height zero. The bottom is at minus the board thickness.

```json
{
  "version": 1,
  "name": "Test lead",
  "size_mm": [25, 12],
  "components": [
    {"reference":"J1","value":"Probe","footprint":"Header_1x1","at_mm":[5,6],"nets":["Sense"]},
    {"reference":"TP1","value":"Sense","footprint":"TestPoint","at_mm":[20,6],"nets":["Sense"]}
  ],
  "traces": [
    {"net":"Sense","layer":"F.Cu","width_mm":0.35,"points_mm":[[5,6],[20,6]]}
  ]
}
```

| Field | Meaning |
| --- | --- |
| `size_mm`, `thickness_mm` | Rectangular width and height. Thickness defaults to 1.6 mm. |
| `clearance_mm`, `edge_clearance_mm` | Minimum gaps between unrelated features and to the edge. Defaults are 0.2 and 0.25 mm. |
| `components` | List of front-side components. Each needs a unique `reference`, a `value`, a `footprint` and an `at_mm` centre. Optional `rotation_deg`, `color` and `body_mm` change placement and appearance. |
| `nets` on a library component | Names in pad order. Supply one per pin. Use an empty string for an unused pad or omit the list for all unused pads. |
| `holes` | Optional non-plated drills with `at_mm` and `diameter_mm`. Drills must be separate and fully inside the board. |
| `traces` | Optional tracks. Set `net`, `width_mm` and an ordered `points_mm` polyline. Layer defaults to `F.Cu`. Select `B.Cu` for the back. Route PCB tracks explicitly. The automatic router handles external wires. |

The catalogue includes `R_0805`, `C_0805`, `LED_0805`, `DIP_8`, `SOIC_8`, `Terminal_2`, `TestPoint` and `Header_1x1` through `Header_1x32`. Check pad numbering and dimensions against your actual parts. The models use representative envelopes.

For custom footprints supply `body_mm` (width, depth, height) and `pads` with local coordinates. Assign each net on its pad. Pin and reference names exclude dots so `J1.1` unambiguously names a contact.

```json
{
  "reference":"P1","value":"Feed","footprint":"Custom pair",
  "at_mm":[12,8],"body_mm":[6,3,2],"color":"#395371",
  "pads":[
    {"pin":"A","at_mm":[-1.5,0],"size_mm":[2,2],"shape":"circle","drill_mm":1,"net":"Feed"},
    {"pin":"B","at_mm":[1.5,0],"size_mm":[2,1.5],"shape":"oval","net":"Return"}
  ]
}
```

Choose `rect` (default), `circle` or `oval`. A positive round drill creates a plated pad that connects both layers. Omitted or zero drills produce front surface pads.

## Use the output

- `plan.json` includes the resolved pads. Edit pad nets directly here, or keep your original compact library plan for redesigns. Optional `source.json` preserves the starting scene.
- `report.json` contains [connectivity and design checks](pcb-checks.md). A completed build can report `pass:false`. Review `warnings` before proceeding. Invalid geometry or unsupported input stops the command.
- `netlist.json`, `bom.csv`, `schematic.svg` and `board.kicad_pcb` provide the net groups, part list, printable logical diagram and editable board. The diagram uses blocks and net labels. KiCad schematic editing, zones, vias and other unsupported entities are described in [KiCad exchange](kicad.md).
- `scene.json`, `model.glb` and `preview.png` give the editable 3D model, Packed GLB and quick inspection image. Use the PCB layout for production data. The 3D copper, contacts and packages are visual approximations.
- `ports.json` provides wiring anchors for regular single-row headers. Copy the required entries into a wiring plan's `connectors` array. Anchors use the contact part's centre and follow its translation. Update directions and offsets after rotating the assembly. Recopy net declarations after editing the board.

A plan supports up to 128 components, 1,024 pads, 128 holes, 512 traces and 4,096 trace points. The normal scene limits of 512 parts, one million vertices and 8 MiB of JSON still apply. Check the board against real footprints, electrical requirements and fabrication rules before ordering.
