# Fit and verify a curved panel

A panel can have the right bounding box and still have the wrong crown or corner radius. Use known XYZ stations to reconstruct the shape. Reserve other measurements for testing. A single uncalibrated photograph supplies no physical scale or hidden surface data.

## Try the vehicle fascia

The [generator](../examples/agents/fascia.py) makes an original front fascia and an analytic reference for its painted upper edge. All distances here use millimetres. The [MCP client](../examples/agents/surface.py) needs Python 3 and the standard library. From the repo root, choose new directories and run the following commands.

```sh
cargo build --locked
feta="$PWD/target/debug/feta"
python3 -B examples/agents/fascia.py -o out/fascia
cd out/fascia
"$feta" build scene.json -o fascia.glb
"$feta" build coarse.json -o coarse.glb
python3 -B ../../examples/agents/deviation.py "$feta" coarse.glb fascia.glb check.json --columns 256 -o deviation.svg
"$feta" render fascia.glb --studio --view front --size 1200x480 -o fascia.png
python3 ../../examples/agents/surface.py "$feta" check fascia.glb check.json
python3 ../../examples/agents/surface.py "$feta" fit fit.json -o panel
python3 ../../examples/agents/surface.py "$feta" check panel/model.glb check.json
```

Open `deviation.svg` to compare the exported surfaces. The [map example](../examples/agents/deviation.py) uses the same tolerance scale on both panels. Teal cells pass. Orange and red cells exceed tolerance. The axes follow sample order, so uneven station spacing is displayed uniformly.

For a failure case, run `python3 ../../examples/agents/surface.py "$feta" check coarse.json check.json` from the same directory. Exit 1 means a tolerance miss. Exit 2 signals an invalid request or processing error.

- `coarse.json` uses flat triangles through the same 36 stations as the spline in `scene.json`. Only the painted brow changes.
- `check.json` samples the original design at 12,288 locations between stations. These checks cover the brow alone. Neither the rest of the vehicle nor any production part has been measured.
- `fit.json` asks the agent to reduce a separate 9 × 17 survey to an editable grid and test it against those independent locations. The client saves the **panel alone** in `panel/scene.json`, `panel/model.glb` and `panel/report.json` after a successful recheck of the actual exported bytes.

### Reproducible comparison

These results use point-to-triangle distances on the decoded Packed files. The first two rows use the same 4 × 9 station grid. The last row uses the separate fitting survey. All three use the same held-out reference points. Values are rounded to four decimal places.

| Surface | Maximum (mm) | RMS (mm) | Outside 0.3 mm |
| --- | ---: | ---: | ---: |
| Linear triangles | 8.4636 | 4.4527 | 12,288 |
| Interpolated panel | 0.1033 | 0.0626 | 0 |
| Agent fit with 4 × 4 retained stations | 0.0822 | 0.0323 | 0 |

The analytic reference is bicubic, which the interpolant can reproduce. Real measurements can contain noise or features between stations. Adding triangles improves the approximation of a fitted surface but cannot supply missing measurements.

## Use the agent tools

Both tools are read-only. Use [MCP or JSON Lines](agent-interfaces.md). Search with `fit surface to grid` or `point cloud deviation`. This example fits a 100 mm arch with 12 mm rise and a single held-out measurement.

```json
{
  "op": "fit_surface",
  "args": {
    "name": "arch", "unit": "mm", "tolerance": 0.2,
    "grid": [
      [[0,0,0], [50,0,12], [100,0,0]],
      [[0,40,0], [50,40,12], [100,40,0]]
    ],
    "checkpoints": [[25,20,9]]
  }
}
```

1. Register input points in the same world frame. Use `m` (default), `mm`, `cm` or `in` for all points and the tolerance. Keep rows and columns in consistent order. Supply dimensionless `u` per column and `v` per row for irregular sampling. Both default to uniform intervals. Each adjacent increase must be at least 0.0000001 of the full span.
2. Inspect `pass` and `report`. Feta starts with the corners. It adds the row and column of the largest error at the original parameter values until the maximum residual fits half the tolerance. The other half covers conversion to triangles. Set `maxRows` and `maxColumns` from 2 to 64 to limit editable samples. Greedy refinement can miss a feasible smaller grid.
3. Compare `initialErrorMm` with `fitErrorMm` for the maximum parameter-matched error before and after fitting. `selectedRows`, `selectedColumns` and `worstGridIndex` use zero-based indices. The native and Packed checks measure nearest-triangle distances for the original grid in row order followed by the optional checkpoints. Checkpoints never drive the fit. Supply up to 16,384 points in total.
4. A missed tolerance or exhausted control limit returns `pass:false` and `part:null`. Use `report.reason`, inspect the worst location and add survey stations where needed. Invalid grids, singular sample frames, folded triangles and resource limits raise tool errors. Split complicated shapes into panels at seams or sharp creases.
5. On success, check the target name and use `put` with the returned `part` and `ifRevision` set to the returned revision. The output uses metres. Preserve that part to edit the grid or add materials. A name already in use will replace the existing part.

Run this request after applying the arch.

```json
{
  "op": "measure_surface_error",
  "args": {
    "name": "arch", "unit": "mm", "tolerance": 0.2,
    "points": [[25,20,9], [50,30,12], [75,20,9]]
  }
}
```

This checks both `native` and decoded `packed` geometry. To check another export, pass its self-contained static GLB as `glbBase64`. The result then covers only `delivered`. Pass requires every sample within the specified tolerance on every checked surface. For inclusive comparisons Feta allows up to eight double-precision epsilon units at the coordinate scale, capped at one billionth of the tolerance. Zero tolerance has no slack. Split batches above 16,384 points or when the query exceeds eight million tree visits.

Set `includeSamples:true` to receive `samples` in input order. Each entry contains `errorMm` and the three components of `deltaMm`. Use these for a deviation map or a batch correction. The default compact report avoids sending thousands of vectors to an agent.

Review `outsideTolerance`, `rmsErrorMm`, nearest-rank `p95ErrorMm`, `maxErrorMm` and `worst`. The latter gives the zero-based index, reference, closest point and `deltaMm` from the mesh toward the reference. Use it to locate the error. Moving a control point by that vector can also affect its neighbours. Recheck the full set after each edit.

## Geometry and limits

The [scene shape](model-format.md) `spline_surface` takes a rectangular 2–64 by 2–64 XYZ grid and a positive tessellation `tolerance`. Local polynomials through up to four neighbours give shared derivatives for a continuously differentiable bicubic surface. It interpolates every retained station. Normals follow the column tangent crossed with the row tangent. Set `flip:true` to reverse both normals and winding. UVs follow normalized parameters. Packed exports keep float32 positions for this shape.

For each Bézier patch, let A, B and C bound the lengths of its two pure and one mixed second derivatives. Feta uses six times the largest pure second control difference and nine times the largest mixed difference. With n and m subdivisions, the positional bound is

```text
A/(8 n²) + B/(8 m²) + C/(4 nm) + float32 position allowance
```

The first two terms bound linear interpolation along each axis. The mixed term covers splitting a bilinear cell into two triangles, even when all four edges are straight. Shared subdivision counts along each strip keep internal edges connected. The shape has a 250,000 vertex budget. Near the float precision limit, use a local origin.

`boundMm` estimates tessellation error relative to the fitted surface. It excludes noise, interpolation error between measurements, subsequent transforms and downstream conversions. A sampled point-to-mesh test is one-way. It can miss extra geometry, overshoot, self-intersections and errors between samples. Check silhouettes and inspect additional cross-sections. Use [`scene_thicken`](thicken.md) to close the open skin and check its wall before manufacturing.

The bound uses the [Bézier convex hull property](https://pages.mtu.edu/~shene/COURSES/cs3621/NOTES/surface/bezier-properties.html), also used in [Open CASCADE 8.0.2](https://github.com/Open-Cascade-SAS/OCCT/blob/V8_0_2/src/ModelingData/TKGeomBase/GeomBndLib/GeomBndLib_BezierSurface.cxx#L29-L38). See [CGAL 6.2.1 on sampled distances](https://github.com/CGAL/cgal/blob/v6.2.1/Polygon_mesh_processing/include/CGAL/Polygon_mesh_processing/distance.h#L1185-L1211) and the [Khronos position quantization rules](https://github.com/KhronosGroup/glTF/blob/5fee79829eb718a9a62c5913de82ef0b02f81f05/extensions/2.0/Khronos/KHR_mesh_quantization/README.md#L72-L94) for related verification and export considerations.
