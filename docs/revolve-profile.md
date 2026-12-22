# Turn a solid from a rounded profile

Use `revolve_profile` for a shaft, grooved pulley, wheel or bushing. Draw the cross-section once in millimetres and give each corner a radius. Feta trims the straight spans, samples the rounds and revolves the profile through 360 degrees. The operation works locally with the native [lathe](model-format.md).

## Build a grooved pulley

Search `discover_tools` for `turned pulley`, then request `{"name":"revolve_profile"}` for the schema. Send these arguments over [MCP](agent-interfaces.md) or JSON Lines.

```json
{
  "name": "pulley",
  "profile_mm": [[0,45],[8,45],[8,32],[22,32],[22,45],[30,45],[30,6],[0,6]],
  "fillets_mm": [2,1,5,5,1,2,0.75,0.75],
  "tolerance_mm": 0.01
}
```

1. Read each pair as **[axial station, radius]**. The rim radius of 45 mm gives a 90 mm diameter. The groove floor is at radius 32 mm and the final two points define a 12 mm through bore.
2. Check `measurements.watertight`, `boundsMm` and `errorBoundMm`. Expect a span of 90 × 30 × 90 mm and a surface bound at most 0.01 mm. Area and volume describe the generated mesh.
3. The proposal leaves the session unchanged. Call `put` with the returned `part` and use the returned `revision` as `ifRevision`. An existing part with that name will be replaced. The part is in metres. Preserve `material.keep_positions:true` when adding finishes so Packed exports keep its float positions.
4. Save the request to change the groove or corner radii later. The returned lathe stores the sampled profile. After an edit, rebuild from the request and verify the new model with [surface measurements](spline-surfaces.md).

## Make a solid shaft

For a solid without a bore, start and end on the axis. The example uses a positive X axis and puts station zero at a specified world point.

```json
{
  "name": "journal",
  "axis": [1,0,0],
  "origin_mm": [15,0,0],
  "profile_mm": [[0,0],[0,12],[12,12],[12,7],[38,7],[38,0]],
  "fillets_mm": [0,1,1,2,0.5,0]
}
```

- Station increases along `axis`, which defaults to +Y through the world origin. Supply a nonzero direction. Negative stations are allowed.
- Use 3–1,024 pairs in either winding. A section with positive radii closes automatically. For an axial solid only the first and last radii can be zero. Leave both endpoints sharp. Avoid repeated points, crossings and backtracking.
- Omit `fillets_mm` for straight spans or supply one radius per point. Use zero to keep a corner sharp. Rounds can meet at a shared tangent. Overlapping trims fail. If closely spaced arcs cannot be distinguished safely, reduce the radii or tighten the tolerance.

## How the tolerance works

The default `tolerance_mm` is 0.01 mm. A chord spanning angle θ on radius R misses its circle by at most `2 R sin²(θ/4)`. The tool reserves a world-coordinate rounding allowance, uses up to 256 sides around the axis and divides each corner arc into enough chords for the remaining allowance. A filleted profile initially targets 60% of the available budget for rings. The actual ring error determines the remaining arc budget.

Between two adjacent stations, corresponding chords span a planar trapezoid or a triangle at a pole. The largest ring gap bounds the gap along that band. Adding the maximum profile gap and position rounding gives the reported `errorBoundMm`. The calculation conservatively uses the largest input radius before trimming. Feta rejects requests it cannot bound within the native limits of 256 sides and 1,024 sampled profile points. Large offsets from the origin also reduce available precision.

The bound applies to the original tessellation with positions preserved. Recheck after scaling, simplifying or quantizing. Manufacturing variation and fit need separate [tolerance checks](tolerance.md). For an analytic CAD sketch and partial revolutions, use the [CAD feature workflow](parametric-cad.md).

## Reproduce the comparison

Run the [Python example](../examples/agents/pulley.py) with fresh output directories. All three modes inspect the same profile in a new compact MCP session and save the request, editable scene, Packed GLB, sample set and report.

```sh
python3 examples/agents/pulley.py feta --baseline -o coarse
python3 examples/agents/pulley.py feta --manual -o tuned
python3 examples/agents/pulley.py feta -o turned
```

The manual paths call `geom_fillet_corner` and `geom_sample_arc` for each of eight corners. The baseline chooses four chords per corner with the lathe default of 32 sides. The tuned version uses 16 chords per corner, 256 sides and float positions. The new path chooses the resolution from the tolerance. All paths then call `put`, `check_scale`, `inspect_geometry`, `measure_surface_error` and `export`.

The comparison excludes two discovery calls per session. It measures 1,904 points generated from known quarter circles and straight spans at angles independent of the mesh. These are sampled distances from reference points to triangles. The computed bound is a separate result.

Measured on Linux x86-64, using `90d2834` for the two existing paths and the new tool for the automatic path, all three solids passed the same size and watertightness checks.

| Path | Calls | Triangles | Packed bytes | Max native error | Max Packed error |
| --- | ---: | ---: | ---: | ---: | ---: |
| Four chords per round | 21 | 2,560 | 13,564 | 0.249914 mm | 0.267202 mm |
| Hand-tuned, float positions | 21 | 69,632 | 458,972 | 0.005876 mm | 0.005876 mm |
| `revolve_profile`, 0.01 mm | 6 | 42,336 | 285,384 | 0.009413 mm | 0.009413 mm |

The automatic and hand-tuned meshes both met the target. The hand-tuned mesh had the lower peak error. The automatic path used 196 sides and 108 profile points for a calculated bound of 0.009642 mm. The call counts describe client work and exclude any wall-clock comparison.

## Design references

[build123d 0.15.0](https://github.com/build123d/build123d/blob/v0.15.0/src/build123d/objects_curve.py#L1618-L1673) (18 December 2026) supports radii per vertex and zero for a sharp corner. [Open CASCADE 8.0.2](https://github.com/Open-Cascade-SAS/OCCT/blob/V8_0_2/src/ModelingData/TKGeomBase/GCPnts/GCPnts_TangentialDeflection.cxx#L495-L518) (22 November 2026) relates circular sampling to linear deflection. Feta uses the equivalent half-angle formula and shares its tangent construction with `geom_fillet_corner`.
