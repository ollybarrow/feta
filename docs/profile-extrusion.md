# Extrude an editable profile

Use `extrude_profile` for a plate, bracket, rail or other solid with a constant cross section. One request defines the outline, all through cuts and the depth. Feta builds and measures the mesh locally, with no CAD worker. Keep the returned part to change a radius, move a slot or tighten the curve tolerance later.

## Build a mount

Search `discover_tools` for `plate with slots` and request the schema by name. Send the following arguments to `extrude_profile` through [MCP](agent-interfaces.md). For JSON Lines, wrap them in an object with `op` and `args`.

```json
{
  "name": "mount",
  "distance_mm": 5,
  "tolerance_mm": 0.01,
  "profile": {"type": "rectangle", "size_mm": [100, 60], "radius_mm": 8},
  "holes": [
    {"type": "circle", "center_mm": [-32, 0], "radius_mm": 4},
    {"type": "slot", "center_mm": [20, 0], "length_mm": 30, "width_mm": 8, "angle_deg": 30}
  ]
}
```

1. Check `measurements.watertight`, `holeCount` and `boundsMm`. Expect two openings, with bounds near `[[-50,-30,0],[50,30,5]]` mm. Area and volume come from the generated triangles.
2. The proposal leaves the scene unchanged. Call `put` with the returned `part` and set `ifRevision` to the returned `revision`. Use a fresh part name to avoid replacing an existing part.
3. To change only the thickness and corner radius, call `edit` with the arguments below. Replace 1 with the revision from `put`. Omitted values keep their dimensions. Supplying `holes` replaces the entire list.

```json
{"name":"mount","ifRevision":1,"changes":{"unit":"mm","shape":{"distance":7,"profile":{"radius":12}}}}
```

A saved [scene](model-format.md) uses `shape.type` of `profile_extrusion`. In a scene, drop the `_mm` suffix from length fields, specify `tolerance` explicitly and use the [part unit](units.md). Returned parts use metres. Angles always use degrees.

## Define the section

- The plane letters give the local coordinates in order. Positive distance runs along +Z for `xy` (default), +Y for `xz` and +X for `yz`. A negative distance reverses the extrusion. The first cap is at the world XYZ `origin_mm`, default `[0,0,0]`.
- The outer `profile` and each cut in `holes` accept the same contours. The default `center_mm` is `[0,0]` in plane coordinates.
- A `rectangle` takes `size_mm` and an optional `radius_mm` up to half the shorter side. A `circle` takes `radius_mm`. A `slot` takes overall `length_mm` including both round ends, `width_mm` up to that length and optional `angle_deg` from the first plane axis toward the second.
- A `polygon` takes `points_mm` in either winding. Feta closes the ring. Use a simple outline with no crossings or backtracking. Keep every hole strictly inside, separate from other holes and unnested. The sampled gap between contours must exceed twice the tolerance.
- Alternatively, pass a [profile tool’s](profile-tools.md) `feature.resolved` as `sketch` alongside `name`, `distance_mm` and optional `tolerance_mm`. The sketch supplies the plane, origin and contours. Polygon edges remain straight. Specify analytic contours directly when a radius matters.

The default tolerance is 0.01 mm. For each radius, Feta chooses the number of chords to keep the arc-to-chord gap within 80% of the tolerance and checks mesh coordinate rounding against the remaining 20%. Packed export keeps the full float32 positions. If the precision check fails, move the part nearer the origin or relax the tolerance. Limits are 256 holes, 4,096 points per contour and 8,192 sampled points total.

This is a mesh workflow. Use [CAD history](cad-tools.md) for STEP solids, blind pockets or downstream feature operations. A mesh deviation target alone cannot predict manufacturing accuracy.

## Check a seven-hole drive plate

The [Python client](../examples/agents/plate.py) needs only the standard library and a Feta executable. Use new output directories.

```sh
cargo build --locked
python3 -B examples/agents/plate.py target/debug/feta -o out/plate
```

Open `model.glb` or reload `scene.json`. The client saves the input dimensions, independent reference points and `report.json`. It checks for a closed single component with seven through holes. It then measures the Packed GLB at mid-depth against 7,200 points along the R32 corners, 42 mm central bore, four 7 mm bolt holes and both ends of two 24 × 8 mm slots. These sample errors describe this 160 × 96 × 6 mm plate.

For the earlier workflow, install the [optional CAD backend](cad.md#install-the-optional-cad-kernel) and run the comparison below. It writes the report before exiting with 1 if the geometry misses tolerance.

```sh
python3 -B examples/agents/plate.py target/debug/feta --baseline -o out/plate-before
```

| Workflow | Calls | Max error | RMS error | Outside 0.010 mm | Packed bytes |
|---|---:|---:|---:|---:|---:|
| Sketch recipes and CAD rebuild | 10 | 0.06025 mm | 0.02418 mm | 5,076 | 15,136 |
| Native profile extrusion | 5 | 0.00770 mm | 0.00549 mm | 0 | 24,360 |

Measured against [main at e5881b1](https://github.com/ollybarrow/feta/commit/e5881b14c7f070cbf20ecb2055d988ff598e8aff) with cadquery-ocp 7.8.1.1.post1. Both paths use the same probes and exclude two discovery calls each. The comparison uses the existing rounded rectangle and slot recipes, a flange hole pattern and `cad_rebuild` at 0.005 mm. The recipes already contain straight edges at 5° intervals. Changing the CAD meshing setting cannot recover those original arcs.

## Implementation references

[Open CASCADE 8.0.2](https://github.com/Open-Cascade-SAS/OCCT/blob/V8_0_2/src/ModelingData/TKGeomBase/GCPnts/GCPnts_UniformDeflection.cxx#L184-L205) (22 November 2026) derives angular spacing from radial deflection. Feta uses an equivalent half-angle formula to avoid subtracting nearly equal numbers. [Manifold 4.0.0](https://github.com/elalish/manifold/blob/v4.0.0/src/constructors.cpp#L38-L104) (9 December 2026) illustrates winding the caps and joining each contour. The mirrored-hole cases in [Mapbox Earcut 3.2.5](https://github.com/mapbox/earcut/releases/tag/v3.2.5) (15 December 2026) motivated independent checks of both cap area and directed edge pairing after triangulation with Rust’s `earcutr`.
