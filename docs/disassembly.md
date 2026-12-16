# Intelligent disassembly and exploded views

Feta finds an order for removing individual solids, checks straight movement against the remaining geometry, then separates the parts in an exploded layout. It also exports a reversible sequence for inspection. The source stays assembled.

![The exploded Cove driver in the offline viewer, with a timeline and an ordered list of removable parts](images/disassembly.png)

## Try the speaker driver

Use the nine-part [Cove example](../examples/disassembly/scene.json) from the repository root. The model is ready to use. Rebuilding the mesh with the optional [generator](../examples/disassembly/generate.py) requires Python and SciPy.

```sh
feta disassemble examples/disassembly/scene.json
feta disassemble examples/disassembly/scene.json --plan examples/disassembly/rules.json -o cove
```

The first command prints the automatic order. The second applies [service constraints](../examples/disassembly/rules.json), including the required screw and lid order, and saves a review bundle. Use a new directory with an existing parent. `feta explode` and `feta assembly disassemble` accept the same arguments. Flags `--anchor PART`, `--direction +y` and `--gap-mm 12` override the corresponding plan options.

Open **`cove/viewer.html`** in a WebGL browser. It contains all the geometry and runs offline. Pick a part or its row to highlight it. Drag or use the arrow keys to orbit, Shift-drag to pan, and scroll or pinch to zoom. Play the removal steps, drag the timeline to a position, or reverse the sequence to see reassembly. Travel guides show the motion relative to the fixed base. A text list remains available if WebGL is disabled.

| File | Purpose |
| --- | --- |
| `source.json`, `rules.json` | Replay with the same geometry and effective input rules. |
| `report.json`, `instructions.md` | Inspect the order, world directions, offsets, limitations and diagnostics. |
| `exploded.json`, `exploded.glb`, `preview.png` | Edit, export and inspect the separated pose. |
| `motion.json`, `animated.glb` | Replay the generated [slider joints](motion.md) or view the standard glTF animation. |
| `viewer.html` | Interactive model, timeline, selection and travel guides. |

Freeze a frame one second into the clip or render the final exploded model with a transparent background.

```sh
feta pose cove/animated.glb --time 1 -o two-screws.glb
feta render cove/exploded.glb --studio --transparent --4k -o cove-4k.png
```

## Specify service constraints

Use a Feta scene or snapshot containing 2–120 named, closed parts and up to 400,000 triangles. Each name moves as one rigid body, even if it contains several disconnected shells. For a source assembly, run [the mate solver](assembly.md) first and use its solved `scene.json`. For imported geometry, preserve separate parts during [import](reverse.md). The planner cannot infer separate rigid parts from a fused surface.

A rules file accepts these optional fields. Use exact names, including case.

| Field | Meaning |
| --- | --- |
| `anchor` | Fixed part. By default Feta favours a non-fastener named `base`, then a name containing the word base, then larger bounding volume. |
| `preferredDirection` | Prefer one of `+x`, `-x`, `+y`, `-y`, `+z` or `-z` when free. Y is up. |
| `directions` | Map a moving part name to a nonempty array of allowed directions. For example, `{"lid":["+y"]}` requires an upward lift. Other moving parts may use all six directions. |
| `before` | Ordering pairs such as `[["screw-1","lid"]]`. Every first part must be out before the second is eligible. Duplicate pairs, cycles and dependencies requiring the anchor to move are invalid. |
| `fasteners` | Prioritise the named parts when accessible. Omit for word-based recognition of screw, nut, bolt, washer, fastener, rivet and clip. An empty list disables detection. |
| `gapMm` | Display spacing in millimetres, from 0.01 to 100,000. Defaults to 15% of the largest span, clamped to that range. It has no effect on path clearance. |

## Use from an agent

Both tools are read-only and accept an explicit `scene` or the current session. The examples below run together in `feta serve` and work through [MCP](agent-interfaces.md) with the same arguments.

```jsonl
{"op":"load","args":{"scene":{"version":1,"name":"Housing","parts":[{"name":"base","shape":{"type":"box","center":[0,0.003,0],"size":[0.08,0.006,0.06]}},{"name":"spacer","shape":{"type":"box","center":[0,0.009,0],"size":[0.04,0.006,0.04]}},{"name":"lid","shape":{"type":"box","center":[0,0.014,0],"size":[0.08,0.004,0.06]}}]}}}
{"op":"plan_disassembly","args":{"anchor":"base","preferredDirection":"+y","gapMm":12,"ifRevision":1}}
{"op":"exploded_view","args":{"anchor":"base","preferredDirection":"+y","gapMm":12,"progress":0.5,"ifRevision":1}}
{"op":"exploded_view","args":{"anchor":"base","preferredDirection":"+y","gapMm":12,"ifRevision":1}}
{"op":"plan_disassembly","args":{"anchor":"base","directions":{"spacer":["+y"]},"before":[["spacer","lid"]],"ifRevision":1}}
```

The first plan moves the lid up by 24 mm and then the spacer by 12 mm. At `progress: 0.5` only the lid has moved. The last request illustrates a conflict. The lid obstructs the spacer and the ordering rule forbids moving the lid first. Inspect `blocked[].byDirection` for physical obstructions and `blocked[].waitingFor` for unresolved prerequisites. CLI failures use a nonzero exit and, when given a new destination, publish just the source, rules, report and instructions.

On success both tools return `steps` and `motion`. Each step has a signed direction, an offset vector in **metres** and a distance in **millimetres**. Each move takes half a second with smooth easing. Pass `motion` as the `plan` for `animate` with the original scene loaded. `exploded_view` additionally returns an editable `scene`. The progress fraction runs from 0 (assembled) to 1 (fully exploded, the default). Load the returned scene explicitly to adopt it. The simpler [scene_explode](modelling-tools.md) and manual [explode_mm](assembly.md#exploded-views-and-verification) controls remain useful for illustrations without path checks.

## What a pass covers

Feta considers eligible moves in a stable order, preferring accessible fasteners, the requested direction and short exits from the assembly bounds. It tests the continuous straight path to the exterior by projecting triangle pairs onto a plane perpendicular to travel and comparing their depth over the overlap. This handles obstructions between keyframes and paths through actual holes. The method allows sliding contact. It treats differences within four times single-precision epsilon scaled by axis extent or coordinate magnitude as contact. Work limits on hierarchy visits and projected pairs stop unusually expensive searches with an error.

After choosing the removal order, Feta lays out the parts in reverse order. Each parked part clears the bounding boxes swept by later movements. This can leave extra space around curved or hollow parts. If the planner gets stuck, it returns the partial order and blockers with `pass: false` and withholds the scene and motion.

The checks cover straight, world-axis translations of tessellated solids. Hinged, twisting, flexible and multi-part coordinated removals need a separate [motion plan](motion.md). Verify tool access, thread engagement, joint release, wire slack, gravity, supports and real tolerances separately. The speaker has smooth shanks to illustrate withdrawal after release. Its animation does not simulate unscrewing.
