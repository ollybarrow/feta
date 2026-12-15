# Route wires around parts

The [detour harness](../examples/wiring/avoid.json) connects five pairs of pins across a [20 mm block](../examples/wiring/avoid-base.json). Each jacket is 2 mm across. The router keeps at least 1 mm between jackets and between each jacket and the block.

```sh
mkdir -p out
feta wiring check examples/wiring/avoid.json --scene examples/wiring/avoid-base.json
feta wiring build examples/wiring/avoid.json --scene examples/wiring/avoid-base.json -o out/avoid
```

Open `out/avoid/model.glb` to inspect the wires and block together. In `out/avoid/report.json`, look up each wire's `auto_route`, `via_mm`, `points_mm` and `min_bend_mm`. Compare the routed lengths with a check run that omits `--scene`. Without the block each wire spans 100 mm.

## Control the path

Set `"auto_route": true` on the [wiring plan](wiring.md) or an individual wire. It defaults to false. A wire's setting overrides the plan. A nonempty `via_mm` list always selects manual routing. To keep a detour, copy its `via_mm` from the report to the wire. Guides are world positions in millimetres, including any guides along the connector exits. An empty list means the normal path worked without a detour.

Wires are routed in list order. Put fixed paths and critical wires first so later automatic wires avoid them. The router checks rounded paths against earlier wires, scene parts and other connectors. It uses the outside diameter and the plan's `clearance_mm`. It skips each wire's own two connectors and their mounting parts.

## Review the result

The search starts with the normal path. If blocked, it tries detours around the obstruction in three dimensions, favouring short runs with fewer turns. It checks the sampled centre line, including rounded corners. A tight fit can shorten the straight exit or reduce the requested bend radius. Review warnings against the wire and connector specifications.

Part bounds are world-aligned boxes, so angled parts and openings can block feasible routes. The search does not check cable ties, model sag or move earlier wires. Each wire gets up to 128 alternative paths, 18 automatic guides and a budget of four million segment and obstacle pairs. A failed search does not prove a path is impossible. Check endpoint spacing, change wire order or add manual guides, then run the clearance check again.
