# Design, diagnose and rebuild

The seven `design` tools work on copies. They return proposals and evidence while leaving the current revision in place. Use [JSON Lines or MCP](agent-interfaces.md) with Feta. Every example below runs independently with `feta serve`. For the MCP discovery interface, send the operation name and arguments through `call_tool`. Supply `ifRevision` on the outer call when working with the current scene.

## Run two engineering studies

The [Python walkthrough](../examples/agents/engineering.py) runs offline with Python 3.9 or later. Use an empty destination. Add `--step` if [Open CASCADE](parametric-cad.md) is configured.

```sh
cargo build --release --locked
python3 examples/agents/engineering.py target/release/feta out/studies
target/release/feta render out/studies/assembly.glb --studio --transparent --size 1600x1000 -o out/studies/assembly.png
```

1. A 200 mm cantilever deflects too far under a 10 N load. The script diagnoses the original section and searches for a passing depth. It then ranks 256 samples by mass and deflection under identical constraints and checks the lightest passing sample again. Compare `beam-diagnosis.json`, `beam-repair.json` and `beam-review.json`. The inputs and full ranking are saved too.
2. A three-node [thermal model](physics-tools.md) provides an illustrative peak temperature for a vented sensor enclosure. The script compares 1.8, 2.4 and 3.2 mm panels with a minimum lid thickness of 2.2 mm. The 2.4 mm option uses less material than the other passing option. The script saves the assembled model, lays out its three bodies on a 250 × 220 mm bed, runs four local [specialist reviews](coordination-tools.md) and checks the [production package](production-tools.md).

Keep `assembly.json` and `assembly.glb` for the assembled panels. See `assembly.pdf` for their overall dimensions. Use `design.json` for analytic CAD. The optional `assembly.step` contains the three bodies at their assembled positions. The ZIP contains **separated** bodies in 3MF, drawings, the manufacturing bill of materials and inspection data. The through-bolt specification, purchased items and assembly steps are in `assembly-guide.json`. Heat dissipation, wire load and purchase prices are example assumptions. The script makes no physical measurements and sends nothing to a printer.

## Design a panel kit

```jsonl
{"op":"select_engineering","args":{"process":"fdm","peakC":55,"axialN":6400,"bolts":4,"gripMm":18,"volumeCm3":75}}
{"op":"design_product","args":{"brief":"Vented sensor enclosure","sizeMm":[92,28,64],"mountPatternMm":[58,49],"portMm":[14,8],"vents":4,"engineering":{"process":"fdm","peakC":55},"budget":15,"purchasedCost":3.5}}
{"op":"design_product","args":{"brief":"Mounting plate","sizeMm":[100,3,60],"engineering":{"process":"cnc","material":"aluminum_6061_t6"},"requirements":[{"part":"base","metric":"span_z_mm","max":61}]}}
{"op":"design_product","args":{"brief":"Sealed electronics enclosure","sizeMm":[80,20,50],"thicknessMm":2.4}}
```

`design_product` recognises a small vocabulary of whole words in the brief. For reliable control, specify `kind`, features, engineering inputs and numeric limits explicitly. A brief cannot specify arbitrary geometry or certify an operating condition.

| Input | Interpretation |
| --- | --- |
| `kind` | `plate`, `tray` or `enclosure`. Every panel has four aligned corner holes. The tray adds an open frame. The enclosure adds a lid. |
| `sizeMm` | Clear interior X, Y, Z for a frame, overall dimensions for a plate. Y is vertical. Hardware protrusions are excluded. |
| `thicknessMm` | Common base and lid thickness. On a plate use the second entry in `sizeMm`. |
| `mountPatternMm`, `mountDiameterMm` | Four board drills on centred X and Z pitches. The default diameter is 2.7 mm. Check real standoff and board clearances. |
| `portMm`, `vents` | Rectangular lid opening in X and Z and up to 20 slots. These cut through the lid. |
| `sealed` | Reserves sealing stock and blocks open ports, vents and through-board holes. Both joints and the four corner penetrations need sealing and physical ingress testing. The result stays at `needs_review`. |
| `engineering` | Options from `select_engineering`. The kit determines the bolt count, grip and net volume. The default process is FDM unless a material or recognised process is supplied. |
| `requirements`, `visual` | Fixed dimensional, material or visibility checks. An explicit budget also needs a purchase quote to pass. |

Replay `recipe` with a revised brief to regenerate the cut list, stock selection, native scene and verification. CAD `parameters` link thickness and drill diameters across the bodies. Changing `clear_height` moves the lid with the frame. After direct CAD edits, rebuild and check the new bolt length, fit and fabrication limits again. The analytic circles and the polygonal scene bores differ slightly. Volume, mass, cost and requirement checks use the scene mesh. `minCutWebMm` includes the process wall minimum plus the diameter error allowance on both cut edges.

### What selection checks

The illustrative material table covers PLA, PETG, ABS, acetal, 6061-T6 aluminium and S235 steel. The selector checks process compatibility, temperature and nominal strength against `stressMpa × safetyFactor`, then ranks passing choices by material cost per unit volume. Enter a specific `material` before overriding `pricePerKg`. Use the same currency for `budget` and `purchasedCost`. Net material estimates exclude scrap, infill, tooling, labour and delivery.

The metric M3–M12 class 8.8 screen checks tensile stress area using a nominal 640 MPa yield stress. Factored load per bolt is `safetyFactor × sqrt(axialN² + 3 × shearN²) / bolts`. The nominal hole adds `minClearanceMm + 2 × diameterErrorMm` to the shank diameter. The largest hole must leave radial stock of at least 15% of bolt diameter to the nominal hex flats. The length list covers the clamped grip, one nut and two exposed pitches. These are selection heuristics with equal static load sharing. Verify real fastener availability, head bearing area, preload, fatigue, thread engagement and substrate strength separately. A failed selection returns a reason and no proposed kit.

## Diagnose a failure and repair it

```jsonl
{"op":"investigate_failure","args":{"scene":{"version":1,"name":"Bar","parts":[{"name":"bar","shape":{"type":"box","size":[0.1,0.002,0.008]}}]},"baseline":{"version":1,"name":"Bar","parts":[{"name":"bar","shape":{"type":"box","size":[0.1,0.006,0.008]}}]},"requirements":[{"part":"bar","metric":"span_y_mm","min":4}]}}
{"op":"repair_until_valid","args":{"scene":{"version":1,"name":"Bar","parts":[{"name":"bar","shape":{"type":"box","size":[0.1,0.002,0.008]}}]},"plan":{"parameters":{"height":0.002},"dimensions":[{"part":"bar","path":"/shape/size/1","value":"$height"}]},"ranges":{"height":[0.002,0.01]},"requirements":[{"part":"bar","metric":"span_y_mm","min":4}],"budget":20}}
```

The first request identifies a 2 mm shortfall relative to the fixed minimum. The second recognises a direct binding from height to the box span, tests 0.004 m, and replays the accepted scene. For derived dimensions and loads the search also adjusts individual coordinates and samples the allowed ranges. It never changes a requirement. `search_exhausted` means no tested candidate passed. It returns diagnostics for the closest attempt without adopting or returning failed geometry. A malformed request or a search with no measurable candidates returns an error.

`review_like_engineer` and `investigate_failure` check contacts, wall thickness, overhangs and [visibility](vision-tools.md) by default. The default manufacturing screen uses 0.8 mm walls and a 45° overhang limit. Intentional mating faces can trigger contact findings, so inspect an assembled model and its build layout separately. The baseline comparison flags newly observed failure categories or pairs. Inspect the contact report's truncation flag for crowded scenes. `retest.args` omits geometry and prior measurements. Supply the revised model and fresh measurements when retesting.

Pass built-in `team` arguments for specialist checks. Worker execution is available separately with `run_engineering_team`. Supply `physical` arguments from [prototype validation](feedback-tools.md) only for actual readings of that revision. A passing digital report without readings still has `physicalStatus: "unmeasured"`.

## Search or compare

```jsonl
{"op":"generate_alternatives","args":{"scene":{"version":1,"name":"Bar","parts":[{"name":"bar","shape":{"type":"box","size":[0.2,0.002,0.01]}}]},"plan":{"parameters":{"height":0.002},"dimensions":[{"part":"bar","path":"/shape/size/1","value":"$height"}]},"ranges":{"height":[0.002,0.012]},"loadCase":{"part":"bar","spanAxis":"x","loadAxis":"y","support":"fixed_min","loads":[{"at":1,"forceN":-10}],"material":"aluminum_6061_t6","maxDeflectionMm":1},"objectives":[{"metric":"beam_mass_g","direction":"min"},{"metric":"max_deflection_mm","direction":"min"}],"budget":256}}
{"op":"compare_prototypes","args":{"prototypes":[{"name":"thin","scene":{"version":1,"name":"Bar","parts":[{"name":"bar","shape":{"type":"box","size":[0.1,0.002,0.008]}}]}},{"name":"deep","scene":{"version":1,"name":"Bar","parts":[{"name":"bar","shape":{"type":"box","size":[0.1,0.006,0.008]}}]}}],"requirements":[{"part":"bar","metric":"span_y_mm","min":4}]}}
{"op":"review_like_engineer","args":{"scene":{"version":1,"name":"Bar","parts":[{"name":"bar","shape":{"type":"box","size":[0.1,0.006,0.008]}}]},"requirements":[{"part":"bar","metric":"span_y_mm","min":4}]}}
```

- Use a [native parameter plan](parameters.md) and one to eight ranges containing the original inputs. Scene lengths are in metres. Direct count and segment bindings are rounded within the permitted integer range. Each trial starts from the same snapshot. The initial sample is the baseline. Subsequent candidates include extremes and low-discrepancy samples. For exact CAD edits use the [CAD engineering loop](engineering-loop.md).
- `budget` counts attempted trials, including invalid builds. The maximum is 512 or 64 with visual checks. `measured` counts completed assessments. Geometry and pixel work are also bounded. Counts are samples, and identical settings or integer ranges can limit exploration. No global optimum is guaranteed.
- Use `compare_prototypes` for 2–32 distinct names and complete scenes. All candidates share [requirements and objectives](variant-tools.md), optional [beam loads](structural-tools.md), `manufacture` and `visual`. Pass only the checks you intend to require. Search uses the supplied gates. The broader review adds its own default screens.
- Passing models rank by the requested objectives in priority order. Minimum net volume is the default. The Pareto set lists passing samples for which no other sample does at least as well on every objective and better on one. The winner is independently rebuilt and remeasured. `keep` requests up to eight passing results including the winner, within the response limit. If geometry repeats among the selected samples, inspect the parameter bindings. Load `best.scene` explicitly to adopt it.
