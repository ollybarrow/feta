# Bent tubes

Use `sweep_tube` to route a hollow line through 3D waypoints. It returns a measured part and a bend schedule in one proposal. It runs locally without Python or Open CASCADE. For a STEP solid or a non-circular section, see [CAD sweeps](cad-loft.md).

![Teal coolant line with two perpendicular bends and a visible bore at both ends](images/coolant.jpg)

## Build a coolant line

In [MCP discovery mode](agent-toolkit.md#discover-capabilities), search for `bend a hollow tube` and request the schema by name. Send these arguments to `sweep_tube`.

```json
{
  "name": "tube",
  "outside_mm": 18,
  "wall_mm": 2,
  "path_mm": [[0,0,0], [0,0,80], [105,0,80], [105,90,80]],
  "bend_radii_mm": [24,32],
  "tolerance_mm": 0.05
}
```

The path starts along +Z, turns towards +X, then rises along +Y. Each interior point is where the extended straight lines meet. The tool trims them back to fit circular bends. Set `bend_radius_mm` for one common centreline radius or `bend_radii_mm` for one per corner. Omit both for a two-point straight.

Read `measurements` before changing the scene.

| Segment | Start and end in mm | Length in mm | Roll |
| --- | --- | ---: | ---: |
| Inlet | (0,0,0) to (0,0,56) | 56 | |
| R24, 90° | (0,0,56) to (24,0,80) | 37.699 | 0° |
| Middle | (24,0,80) to (73,0,80) | 49 | |
| R32, 90° | (73,0,80) to (105,32,80) | 50.265 | +90° |
| Outlet | (105,32,80) to (105,90,80) | 58 | |

- `centerlineMm` is the developed length, 250.965 mm here. Interleave `straightsMm` and `bends` in path order. A zero straight means adjacent trims meet exactly.
- Each bend includes its centre, start, end, radius, arc length, start station and angle. The normal is the unit cross product of the incoming and outgoing directions. `rollDeg` is the right-handed rotation from the previous normal around the incoming direction. The first bend sets zero.
- `boreMm` is the inside diameter, 14 mm here. `volumeMm3` measures the mesh. `analyticVolumeMm3` multiplies the exact annular area by the developed length. These are nominal dimensions. Allow for tooling, springback and material deformation separately.

To adopt the proposal, call `put` with the returned `part` and its response `revision` as `ifRevision`. The [mesh_buffer](model-format.md) uses metres. Keep `material.keep_positions` true when styling it to preserve float positions in Packed GLBs. Save the request to change dimensions and regenerate the tube later.

## Verify the exported model

Run the [Python example](../examples/agents/coolant.py) from the repository root. Choose new output directories.

```sh
cargo build --locked --bin feta
python3 -B examples/agents/coolant.py out/coolant --feta target/debug/feta
target/debug/feta render out/coolant/model.glb --studio --size 640x440 --samples 24 --camera out/coolant/camera.json -o out/coolant/view.png
```

The client discovers the tool, checks its schema, adopts the proposed part, checks the topology and volume, exports a Packed GLB and measures the exported triangles. It saves the request, scene, camera, GLB, reference points and report. The model has one watertight wall with a through bore. Both ends have flat annular faces.

To repeat the comparison with the [optional CAD backend](cad-loft.md), run the same client with a single radius.

```sh
python3 -B examples/agents/coolant.py out/uniform --feta target/debug/feta --cad-radius 28
```

The existing single CAD sweep accepts one bend radius. Two R28 bends give the same developed length and nominal volume as R24 followed by R32. The two designs also share endpoints and axis-aligned extents. To detect the difference, the client checks 1,702 independent samples on both cylindrical walls and both quarter-circle bends against the R24/R32 design. Values below are one-way point-to-triangle distances at those samples.

| Route | Maximum error | Points beyond 0.05 mm | Triangles | Packed bytes |
| --- | ---: | ---: | ---: | ---: |
| Single CAD sweep, R28/R28 | 1.693764 mm | 1,423 | 6,714 | 52,388 |
| Native tube, R24/R32 | 0.023369 mm | 0 | 15,600 | 110,360 |

Both runs used five tool calls after discovery. The native mesh spends more triangles on the curves. The CAD result used the same 0.05 mm tessellation setting and preserved float positions. Its error here primarily reflects the difference in requested radii.

## Precision and limits

The default surface tolerance is 0.05 mm. Feta uses the exact tangent at each station to transport a circular frame. It chooses the ring sides and bend steps together, accounting for interpolation across triangle diagonals. `errorBoundMm` includes a float rounding allowance. [Measure the delivered GLB](spline-surfaces.md) again after changing export or simplification settings.

Use 2–128 XYZ points. Each interior point must turn, and each bend radius must exceed the outer radius. Overlapping trims, reversals and unresolved thin sections fail. A conservative clearance check can reject close returns, including nearby flat ends. For dense paths, increase the tolerance or simplify the route to fit 512 sides, 1,024 rings and 100,000 vertices including the rims.

The radius inputs follow the open-path convention of [build123d 0.15.0 FilletPolyline](https://github.com/build123d/build123d/blob/v0.15.0/src/build123d/objects_curve.py#L1618-L1673) (18 December 2026). The frame update reuses Feta’s loft transport, comparable to [three.js r188](https://github.com/mrdoob/three.js/blob/r188/src/extras/core/Curve.js#L396-L418) (21 December 2026).
