# Verify and optimise a Feta scene

Use these read-only [MCP or JSON Lines tools](agent-interfaces.md) on an editable scene. A goal such as “choose the lightest printable shim that spans at least 15 mm” becomes a measurable constraint, a manufacturing screen and a ranking objective. Define requirements before searching so every candidate faces the same tests.

## Try six shim designs

Run `feta serve` and send these two lines on one connection. For MCP, supply each `op` as the tool name and each `args` object as its arguments. The example assumes a fresh session.

```jsonl
{"op":"load","args":{"scene":{"version":1,"name":"Fixture","parts":[{"name":"shim","shape":{"type":"box","center":[0,0,0],"size":[0.020,0.002,0.010]}}]}}}
{"op":"optimise_design","args":{"ifRevision":1,"plan":{"parameters":{"length":0.020,"height":0.002,"half":{"$div":["$height",2]}},"dimensions":[{"part":"shim","path":"/shape/size/0","value":"$length"},{"part":"shim","path":"/shape/size/1","value":"$height"},{"part":"shim","path":"/shape/center/1","value":"$half"}]},"variables":{"length":[0.010,0.020],"height":[0.0005,0.0015,0.0025]},"manufacture":{"wallMm":1,"overhangDeg":45},"requirements":[{"metric":"span_x_mm","min":15}],"densityGcm3":2.5,"objectives":[{"metric":"mass_g","direction":"min"},{"metric":"span_y_mm","direction":"max"}],"includeScene":true}}
```

Each candidate starts from the same source. The [parametric plan](parameters.md) keeps the underside on the build plate. Three shims are too short and the 20 × 0.5 × 10 mm shim fails the wall screen. Two qualify.

| Dimensions in mm (X × Y × Z) | Estimated solid mass | Outcome |
| --- | ---: | --- |
| 20 × 1.5 × 10 | 0.75 g | First choice for minimum mass |
| 20 × 2.5 × 10 | 1.25 g | First choice if thickness gets higher priority |

`best.overrides` gives the winning inputs. With `includeScene: true`, a passing run also returns the winning `scene` and `groups`. To adopt it, call `load` with that scene and `ifRevision` set to the returned source revision. Keep the groups with your project. Otherwise the session still contains the original 2 mm shim.

## Verify or review the current scene

```jsonl
{"op":"verify_requirements","args":{"requirements":[{"label":"Footprint","metric":"span_x_mm","part":"shim","min":15},{"label":"Mass budget","metric":"mass_g","max":1.2}],"densityGcm3":2.5}}
{"op":"review_design","args":{"manufacture":{"wallMm":1,"overhangDeg":45}}}
```

- `verify_requirements` accepts up to 32 inclusive bounds in `requirements`, a fixed `loadCase` and a `manufacture` screen in any combination. Supply at least one check. Each requirement needs `metric` and `min`, `max` or both. Optional `label` values must be unique. Inspect `pass` and `checks`. Missing geometry or an unavailable reading produces a failed check with a reason and `actual: null`.
- `review_design` accepts the same fields. It also inspects contact, containment and [manufacturing](manufacturing.md) independently of dimensional failures. The default screen uses 0.8 mm walls and a 45° overhang threshold. The review conservatively flags every contacting pair, including intentional mates. Inspect `interference.hits`, `manufacture.issues` and `recommendations` to resolve findings. For a design with intended contacts, use explicit pair requirements in `verify_requirements` for acceptance.

## Choose measurements

An exact `part` name scopes most measurements. Omit it for the assembled scene. Measurements use the generated triangles before export and packing. The scene and plan use metres. The suffix on each metric gives its result units.

| Metric | Meaning |
| --- | --- |
| `span_x_mm`, `span_y_mm`, `span_z_mm` | Extents along world axes |
| `area_mm2`, `volume_mm3` | Total triangle area or enclosed solid volume |
| `mass_g` | Volume × uniform `densityGcm3` ÷ 1,000 |
| `cost` | Solid mass in kilograms × `costPerKg`, in your price units. Also supply `densityGcm3` |
| `triangles` | Mesh triangle count |
| `parts` | Number of parts in the whole scene |
| `clearance_mm` | Minimum static gap between `part` and `other`. Contact, crossing and containment give a zero gap |
| `interference_pairs` | Count of touching, crossing or contained pairs in the whole scene |
| `safety_factor`, `max_deflection_mm`, `peak_stress_mpa`, `beam_mass_g` | Static beam results. Set `part` inside `loadCase` only |

Volumes require closed, consistently oriented solids. Totals add each part separately, including any overlapping volume. Mass and price assume solid stock and exclude print infill, supports, labour and waste. Use the [printing workflow](printing.md) for process-specific estimates. Solid gap checks require closed meshes. For curved geometry, tessellation can affect measured fit. Non-count bounds allow four times float32 relative machine epsilon for arithmetic round-off. Supply meaningful manufacturing tolerances in the bounds. A sampled manufacturing screen cannot certify printability.

## Compare known candidates

```jsonl
{"op":"compare_variants","args":{"plan":{"parameters":{"thickness":0.002},"dimensions":[{"part":"shim","path":"/shape/size/1","value":"$thickness"}]},"variants":[{"name":"Original","overrides":{}},{"name":"Thin","overrides":{"thickness":0.0015}}],"requirements":[{"metric":"span_y_mm","min":1.2}],"objectives":[{"metric":"volume_mm3","direction":"min"}]}}
```

Supply 2–64 uniquely named variants. Each contains either a complete `scene` or `overrides` for a shared parametric `plan`. Optional `groups` apply to the original scene when using overrides. An empty override map uses plan defaults.

For `optimise_design`, replace `variants` with `variables`. Each of 1–8 literal input names takes an array of distinct numeric settings. Feta evaluates every combination in the supplied grid, limited to 2–64 candidates. Include the original values explicitly if you want them tested. The winner is optimal only within this grid and the supplied checks. The two tools support up to two million triangles per scene and four million generated triangles per search. Dense interference checks have separate computation limits.

### Read the ranking

Both tools require 1–8 `objectives`. Each has a metric and a `direction` of `min` or `max`. Feta filters by the fixed requirements and any manufacturing screen, then sorts passing candidates by the first objective, using later ones to break ties. Equal candidates retain input order. Grid generation visits variable names alphabetically and preserves the order of each array.

- `values` and `measurements` in each ranking row follow the submitted objective and requirement orders. `failedRequirements` uses zero-based indices. Geometry failures have a per-candidate `error`.
- `pareto` lists passing designs for which no alternative improves at least one objective without worsening another.
- If none qualify, `pass` is false, `best` is null and the response omits the scene. Inspect failures before revising the design.
- For precision STEP rebuilds and motion-driven repairs of a CAD feature history, use the [engineering loop](engineering-loop.md).

## Minimise mass while preserving stiffness

Use a fixed [static load case](structural-tools.md) to prevent a lighter candidate winning by exceeding its allowable deflection. The following JSON Lines example loads a rectangular beam, then varies just its depth. Every candidate sees a downward 10 N load at the free end, the same clamped support and a maximum deflection of 1 mm.

```jsonl
{"op":"load","args":{"scene":{"version":1,"name":"Beam test","parts":[{"name":"bar","shape":{"type":"box","size":[0.2,0.01,0.01]}}]}}}
{"op":"optimise_design","args":{"plan":{"parameters":{"depth":0.01},"dimensions":[{"part":"bar","path":"/shape/size/1","value":"$depth"}]},"variables":{"depth":[0.006,0.008,0.010]},"loadCase":{"part":"bar","spanAxis":"x","loadAxis":"y","support":"fixed_min","loads":[{"at":1,"forceN":-10}],"material":"aluminum_6061_t6","maxDeflectionMm":1},"requirements":[{"metric":"safety_factor","min":3},{"metric":"peak_stress_mpa","max":40}],"objectives":[{"metric":"beam_mass_g","direction":"min"},{"metric":"max_deflection_mm","direction":"min"}]}}
```

The 6 mm beam deflects too far. The 8 mm beam weighs 43.2 g and deflects about 0.91 mm. It wins over the stiffer 54 g beam because mass has higher priority.

`loadCase` takes the same inputs as `simulate_load` with `ifRevision` on the outer request. It applies the beam tool’s acceptance criteria, including the default minimum safety factor of 2 and linear deformation limits. Each ranking row includes the beam result and any failure codes. If you also specify a whole-scene density, it must match the beam material. The model assumes a slender, homogeneous rectangular solid under static bending. Confirm material properties and verify the design with appropriate engineering analysis and testing.
