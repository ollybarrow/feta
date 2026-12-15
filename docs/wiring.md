# Build and inspect a wiring harness

Use a wiring plan to connect named pins, route insulated wires through a model and estimate the wire to cut. A plan can stand alone or reference parts in an existing scene. Keep the plan for rerouting. The generated scene is a normal editable Feta model.

Set `"auto_route": true` to [detour around parts and earlier wires](autorouting.md). Route through [cable trays](trays.md), add [protective sleeves](sleeves.md) or start with the header anchors from a [PCB build](electronics.md).

## Try a harness

Build with `cargo build --release --locked` and run from the repository root. Give each build a new directory.

```sh
export PATH="$PWD/target/release:$PATH"
mkdir -p out
feta wiring catalog
feta wiring check examples/wiring/sensor-harness.json
feta wiring build examples/wiring/sensor-harness.json -o out/harness
```

Open **`out/harness/wiring.html`** in a browser. Select W01 to trace the reference wire from J1 to J2, then select J2 to see its pin assignments. Search for a wire, net or connector. Orbit the model, switch camera views or open the cut list. This offline viewer uses the routed centre lines and simplified connector bodies. Open **`model.glb`** for the detailed housings, contacts, cable ties and any host model.

| File | Use |
| --- | --- |
| `plan.json`, optional `source.json` | Regenerate the harness after changing connections or moving a host part. |
| `scene.json`, `model.glb`, `preview.png` | Edit native geometry, open the Packed GLB or check the isometric preview. |
| `wiring.html`, `wiring.svg` | Trace routes interactively or print the connection table and pin assignments. |
| `cut-list.csv` | Read per-wire gauge, colour, routed length, allowances, cut length and smallest bend radius. |
| `pinout.csv` | Look up every contact, including spare and unwired pins. |
| `bom.csv` | Total wire stock by AWG, outside diameter and colour. Also lists physical connectors, ties, trays and sleeves. |
| `report.json` | Inspect warnings, net connectivity, resolved pin locations, wire paths and tie dimensions. |

Use [normal exports](exports.md) to make a faceted STEP or colour 3MF from the same revision.

```sh
feta build out/harness/scene.json -o out/harness.step
feta build out/harness/scene.json -o out/harness.3mf
```

The connector shapes are generic visual models. Check dimensions, pin numbering, fit, conductor ratings and clearances against the actual parts. The checks cover routing and declared connectivity. They do not simulate a circuit, certify an electrical design or produce functional printable connectors.

## A two-wire lead

The [lead example](../examples/wiring/lead.json) connects two opposite-facing parts. Each wire follows a straight 70 mm path. A 5% service allowance and 6 mm for the ends give a cut length of 79.5 mm each.

```json
{
  "version": 1,
  "name": "Two-wire lead",
  "slack_percent": 5,
  "allowance_mm": 6,
  "connectors": [
    {"name":"J1","kind":"plug","pins":2,"at_mm":[-35,0,0],"exit":[1,0,0]},
    {"name":"J2","kind":"socket","pins":2,"at_mm":[35,0,0],"exit":[-1,0,0]}
  ],
  "wires": [
    {"name":"W1","net":"Signal","from":"J1.1","to":"J2.2","color":"#EA533C","awg":24,"diameter_mm":1.4},
    {"name":"W2","net":"Return","from":"J1.2","to":"J2.1","color":"#273953","awg":24,"diameter_mm":1.4}
  ]
}
```

### Connectors and pins

All plan distances use **millimetres**, with Y pointing up. The generated Feta scene uses metres. Each connector requires a unique `name`, a `kind`, `pins`, `at_mm` and `exit`. Set `color` with a six-digit hex value such as `#394961`.

| Kind | Default pitch | Geometry and connectivity |
| --- | --- | --- |
| `plug` | 2.54 mm | Housing and projecting contacts |
| `socket` | 2.54 mm | Housing and recessed contact openings |
| `header` | 2.54 mm | Insulator with extended pins |
| `terminal` | 5.08 mm | Separate screw terminals |
| `splice` | 5.08 mm | Lever block with **all pins internally connected** |
| `anchor` | 2.54 mm | Pin positions without additional hardware, useful for existing models |

- `at_mm` is the centre of the wire exit face. The vector `exit` points outward along the wires. The housing extends in the opposite direction. Optional `up` sets roll. Feta uses world Y as the default, switching to Z near a vertical exit.
- `pins` accepts a count or an ordered list such as `["REF","GND"]`. Numeric pin names start at 1. Use `pitch_mm` for spacing and `rows` for one or two equal rows. The first row sits on the positive up side. Pins within a row advance along the cross product of up and exit. Facing connectors reverse that direction, which is why the example connects J1.1 to J2.2.
- Use `pin_nets` to declare expected nets, for example `{"pin_nets":{"1":"Reference"}}`. A spare pin needs no declaration. Use one wire per pin and give branches distinct contacts on a splice.
- Connector and pin names may contain up to 32 UTF-8 bytes and must exclude dots. A dot separates the two names in a reference. Wire, tray and tie names can use up to 48 bytes and net names up to 96. Names are case sensitive.

### Add wiring to an existing assembly

The [branch plan](../examples/wiring/branch.json) connects a splice to three [modules](../examples/wiring/modules.json). It declares the net at one anchor. All three wires inherit it through the splice.

```sh
feta wiring examples/wiring/branch.json --scene examples/wiring/modules.json -o out/branch
feta wiring check out/branch/plan.json --scene out/branch/source.json
```

With `"part":"Input"`, `at_mm` becomes an offset from the centre of the named part's world-aligned bounding box. Rebuild with the revised source scene to follow translations. Exit and up directions, offsets and intermediate guides remain in world axes. Update them when a part rotates. A source snapshot contributes its scene geometry. Keep the original snapshot for groups and history. Rebuild against the unwired source to avoid duplicating generated parts.

### Route a wire and estimate its length

Each wire needs a unique `name` and two endpoints, `from` and `to`. An explicit `net` or a declared pin net labels the connected group. Otherwise the first wire's name supplies the label. Wires that cross geometrically remain separate. Matching net labels on disconnected groups generate a warning.

| Field | Meaning |
| --- | --- |
| `color` | Insulation colour in `#RRGGBB`. Defaults to blue. |
| `diameter_mm`, `awg` | Insulated outside diameter and optional American Wire Gauge, 0–40. Use the measured diameter when available. With only AWG, Feta estimates the nominal solid conductor diameter plus 0.8 mm. With neither, it uses 1.6 mm. |
| `auto_route` | Boolean, default false. A wire can override the plan. Manual guides take precedence. Resolved guides are saved in the report. |
| `sleeve` | Optional object with radial `wall_mm` and `color`. The router and tie dimensions include the sleeve's thickness. |
| `via_mm` | Ordered world-space corner guides such as `[[-20,0,10],[5,4,35]]`. Corners are rounded, so the curve can pass inside a guide. |
| `lead_mm`, `bend_mm` | Requested straight exit length and bend radius. Both default to four times the outside diameter. The requested bend radius must be at least one diameter. |
| `slack_percent`, `allowance_mm` | Default to zero. Values on a wire override the plan's defaults. Allowance covers both ends together. |
| `clearance_mm` | Plan-wide minimum gap between insulation surfaces or to obstacles. Defaults to zero. |

The route length sums straight segments and circular arcs. The cut length is `route_mm × (1 + slack_percent / 100) + allowance_mm`. Extra stock affects the cut list only. Add guide points to model a physical service loop.

### Bundle wires with cable ties

The [sensor harness](../examples/wiring/sensor-harness.json) includes a main tie and one per branch. Add a `ties` array to the plan. For the two-wire lead, use the following entry.

```json
{"name":"T1","wires":["W1","W2"],"at":0.5,"width_mm":2.5,"color":"#252C36"}
```

`at` is a fraction between 0 and 1 along the first listed wire. Feta fits a band and latch around the named wires at that station. Choose a straight portion where each wire crosses the full band once and runs within 30° of parallel in either direction. Width defaults to 2.5 mm. The reported loop length excludes a fastening tail.

## Interpret the checks

`feta wiring check` returns the complete report without creating files. Both check and build can succeed with `pass:false`. Inspect `warnings` for shortened leads, reduced bend radii, possible pin fit problems, overlaps, missing declared connections or disconnected nets. Invalid references, conflicting assignments, repeated contacts, unusable routes and invalid ties stop the build.

Clearance checks use the sampled centre lines and outer radii, including sleeves. Other connector parts and source parts are approximated by world-aligned bounding boxes. A wire's own two connectors and their mounting parts are excluded. The checks do not cover tie collisions or connector-to-connector interference. Inspect tight fits in the 3D model. The report warns if the search reaches its work or warning limit. Use `via_mm` to steer around obstacles.

A plan supports up to 128 connectors, 32 pins per connector, 512 pins in total, 256 wires, 64 guides per wire, 128 trays and 128 ties. The completed scene must also fit the normal limits of 512 named parts, one million vertices and 8 MiB of scene JSON. The [agent interfaces](agent-interfaces.md) accept the same plan.
