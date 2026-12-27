# Prepare several print plates from one assembly

> Change the drop on this back to 20 mm. Allow 0.2 mm clearance and 1.5 mm head overlap. Keep everything else fixed. Prepare only the case and four posts as flat 3MF plates for a 200 × 160 × 55 mm printer. Leave 5 mm between pieces and around the bed edges.

The agent binds the selected `Back` to the reviewed revision, [refits the keyholes](fit-keyholes.md), checks the reopened assembly and calls `print_plates` on the **new** revision. The agent chooses what to fabricate. Here the screws and electronics stay in the design and off the plates. The original poses and editable design remain available for another revision.

If one rectangular panel is too large even on its own plate, [split the panel](split-panel.md) in the design first. Use the returned section names and the new scene revision for packing.

For curved or angled parts, [search tilted poses](first-layer.md) by specifying `firstLayer`. That option checks section area and balance and allows diagonal rotations before packing. The default search below requires flat contact.

## Agent request

Search [MCP discovery](agent-interfaces.md#mcp) for `print multiple plates`. On the revised display the agent sends these `tools/call` parameters in discovery mode.

```json
{
  "name": "call_tool",
  "arguments": {
    "name": "print_plates",
    "arguments": {
      "ifRevision": 3,
      "parts": ["Back", "Frame", "Bezel", "Post 1", "Post 2", "Post 3", "Post 4"],
      "bedMm": [200, 160, 55],
      "gapMm": 5,
      "marginMm": 5,
      "maxPlates": 3
    }
  }
}
```

Use exact names once each. `bedMm` is usable width, depth and height in millimetres. Gap between footprints and edge margin each default to 5 mm. `maxPlates` defaults to 64. An optional standalone `scene` runs separately and gives a null manifest revision. In that case `ifRevision` still guards the active session.

MCP returns `plate-set.zip` as an embedded resource and the manifest in `structuredContent.manifest`. JSON Lines returns `dataBase64` and `manifest`. Inspect `manifest.json` in the ZIP for the revision, bed, scale, part count and per-plate details. Each `plate-01.3mf`, `plate-02.3mf` and subsequent file has one independent build item per named part in printer coordinates (millimetres, Z up, lower-left origin).

## What the agent can verify

- By default Feta tries the six principal directions that fit with a flat contact patch, ranking by least projected overhang at 45°, largest contact area and shortest height. It chooses each face before packing. Space pressure can turn a part 90° in the bed plane.
- Feta fills rectangular spaces in two orders, by footprint area and longest side, and takes the smaller plate count. The method can miss tighter arrangements. It does not interlock shapes or guarantee the minimum number of beds.
- `placements` reports each part's orientation, measured bounds, contact and estimated overhang. Feta checks gaps and margins after placement with float32 tolerance, reopens every 3MF and compares names and oriented triangles. Each selected solid must appear once. Missing names, invalid topology, multiple shells per part or a failed fit stop the entire delivery.
- Inspect each plate's `checks.parts[].issues`. Thin walls (sampled at a 0.8 mm threshold), unverified thickness and overhangs warrant review even when a ZIP was produced. Recheck adhesion, supports and final positions with the actual printer profile before printing. No slicing, printer commands or physical strength tests run here. See [single-bed printing](printing.md) for slicing and layer previews.

The selection can contain up to 128 parts and 150,000 triangles. The ZIP limit is 6 MiB. Split larger jobs by component, keeping the same revision and checking coverage across the deliveries.

[PrusaSlicer documents multi-bed arrangement](https://github.com/prusa3d/PrusaSlicer/releases/tag/version_2.9.0-alpha1). Feta uses a separate file per bed to avoid depending on a particular slicer's bed grid. Under [3MF Core 1.4.0](https://github.com/3MFConsortium/spec_core/blob/1.4.0/3MF%20Core%20Specification.md) §3.4.3 a consumer can rearrange independent items. Check that import kept the intended layout.

## Reproduce the revision and delivery

The [Claude 3D Builds demonstration](https://claude.com/resources/articles/claude-3d-builds) shows an LED wall enclosure. This benchmark uses an original display, revises its mounting travel and checks the geometry delivered to a small printer. The [headless MCP client](../examples/agents/print_plates.py) replays the agent's interpretation of three known requests. It needs no model service. Developers can run both paths with Python 3.10 or newer and a local build.

```sh
python3 -B examples/agents/print_plates.py target/debug/feta --control -o out/single
python3 -B examples/agents/print_plates.py target/debug/feta -o out/sets
```

Use fresh directories. For each job, compare the assembled GLB, request, recipe and report. [Independent checks](../examples/agents/plate_checks.py) parse each 3MF, undo the placement, compare every triangle and vertex against the assembly export, check the bed limits and probe both slots.

| Job | Plates | Successful plate calls, single-bed → set | Total successful MCP calls after load | Other parts fixed |
| --- | ---: | ---: | ---: | ---: |
| Display, 14 mm drop | 3 | 3 → 1 | 20 → 18 | 18 |
| Same display, 20 mm drop | 3 | 3 → 1 | 20 → 18 | 18 |
| Key rack, 16 mm drop | 2 | 2 → 1 | 19 → 18 | 6 |

The control on Feta `33b1b59` also tries the whole job once before supplying the groups. Counting that failed fit gives 21, 21 and 20 calls. Both paths kept locked parts fixed and met the 0.05 mm slot tolerance across 480 probes per path. These counts compare Feta workflows on the same inputs. They exclude model generation and do not measure Claude or printer performance.
