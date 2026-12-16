# Check a beam under static loads

Use these read-only tools over [MCP or JSON Lines](agent-interfaces.md) to compare sections and materials early in a design. They analyse one straight rectangular beam in the current scene. The model assumes small, static, elastic bending in one plane. A pass applies only to the specified loads, supports, criteria and assumptions.

## Example

Start `feta serve` and send one JSON object per line. In MCP use the same operation names and arguments in `tools/call`.

```jsonl
{"op":"put","args":{"part":{"name":"bar","shape":{"type":"box","size":[0.2,0.01,0.01]}}}}
{"op":"simulate_load","args":{"ifRevision":1,"part":"bar","spanAxis":"x","loadAxis":"y","support":"fixed_min","loads":[{"at":1,"forceN":-10}],"material":"aluminum_6061_t6","safetyFactor":2,"maxDeflectionMm":1}}
{"op":"find_weak_points","args":{"ifRevision":1,"part":"bar","spanAxis":"x","loadAxis":"y","support":"fixed_min","loads":[{"at":1,"forceN":-10}],"material":"pla","maxDeflectionMm":1}}
{"op":"suggest_material","args":{"ifRevision":1,"part":"bar","spanAxis":"x","loadAxis":"y","support":"fixed_min","loads":[{"at":1,"forceN":-10}],"maxDeflectionMm":1,"objective":"min_mass"}}
```

The 200 × 10 × 10 mm bar is clamped on the negative X end. A downward 10 N force acts at the other end. The largest nominal bending stress is 12 MPa at the clamp. With the aluminium preset the 54 g bar deflects about 0.464 mm. With the PLA preset the same load deflects it about 9.70 mm and fails the 1 mm target. The lightest passing preset is `aluminum_6061_t6`.

To compare dimensions, pass the same `simulate_load` arguments as `loadCase` in the [variant tools](variant-tools.md). Keep `ifRevision` on the outer request. Use a fixed load case to require each candidate to meet the original structural targets.

## Inputs

- Select a native `box` by `part` name. A mesh also qualifies when each of its six axis-aligned faces consists of two complementary triangles connecting the box corners. Other geometry, including holes and fillets, requires a different model.
- Choose distinct `spanAxis` and `loadAxis` values from `x`, `y`, `z`. The span must be at least ten times both transverse dimensions. The depth runs along the load axis. Feta converts scene metres to millimetres.
- Choose `support` from `fixed_min` or `fixed_max` for one clamped end, `fixed_both` for two clamps or `simply_supported` for two supports with free rotation.
- Supply 1–16 centreline point loads. The `at` fraction runs from 0 at the minimum span coordinate to 1 at the maximum, independent of which end is fixed. Each `forceN` is signed along the load axis, with magnitude from 1e-9 to 1e12 N. Combine forces at the same location or separate stations by at least 1e-5 of the span. A point force directly on a restrained end is rejected.
- The target `safetyFactor` defaults to 2 and accepts 1–1000. Optionally specify positive `maxDeflectionMm` and `maxMassG`. Include `ifRevision` when using a measurement to drive another edit.

## Mechanical properties

For `simulate_load` and `find_weak_points`, set `material` to a preset name or a custom object with mechanical properties, such as `{"name":"Sample","youngsModulusMpa":3000,"strengthMpa":40,"densityKgM3":1250}`. Visual materials have no influence on these calculations.

| Illustrative preset | Young's modulus (MPa) | Reference strength (MPa) | Density (kg/m³) |
| --- | ---: | ---: | ---: |
| `pla` | 3,300 | 45 | 1,240 |
| `petg` | 2,100 | 40 | 1,270 |
| `abs` | 2,100 | 35 | 1,040 |
| `aluminum_6061_t6` | 69,000 | 276 | 2,700 |
| `steel_s235` | 210,000 | 235 | 7,850 |

For `suggest_material`, omit `material` and optionally supply `materials` with 1–16 distinct names or custom property sets. The default compares all presets. The tool ranks passing candidates first, minimising mass (`min_mass`) or deflection (`min_deflection`). If none passes, `recommended` is null and each candidate includes its failures.

Use measured properties or supplier data for the intended grade, process and temperature. The illustrative values assume a dense isotropic solid. Printed parts can behave very differently across layers and with different infill or wall settings.

## Reading a result

- Check `pass`, `failures` and `advice`. An unmet design target produces a report. An invalid model produces a tool error. An `outside_linear_range` failure indicates deflection over 5% of span or slope over 0.1 rad. Treat these predictions as unreliable.
- The reported `safetyFactor` is reference strength divided by the peak nominal von Mises stress. The requested minimum appears in `targets`. A value below 1 also indicates that the predicted stresses exceed the strength used by the linear model.
- `criticalSection` identifies the most stressed section. `find_weak_points` also returns `weakPoints`, a ranking of the end and load stations. Each `sectionCenterM` locates the undeformed centreline in world metres. `criticalFibres` identifies whether bending at the outer faces or shear at the neutral axis governs.
- `peakDeflectionAt` is a span fraction. `maxDeflectionMm` is absolute and `signedPeakMm` follows the load axis. End `reactions` include signed force and moment. Positive moment rotates the positive span axis towards the positive load axis.

## Calculation and scope

Feta uses a uniform Euler–Bernoulli beam finite element with cubic Hermite shape functions and consistent nodal forces. The solver recovers the piecewise cubic displacement field from the reactions and point loads, checks end equilibrium and compatibility, and finds interior extrema analytically. For width b and depth h, the area moment of inertia is bh³/12. Peak bending stress is 6|M|/(bh²) and peak shear stress is 1.5|V|/(bh). The maximum equivalent stress is the larger of the bending stress and √3 times the shear stress.

This is an early design check. It omits self-weight, transverse shear deformation, load introduction and contact stresses, stress concentrations, other parts, joints, axial load, buckling, fatigue, creep, torsion, impact and thermal effects. Use a suitable higher-fidelity model and physical tests for safety-critical decisions.
