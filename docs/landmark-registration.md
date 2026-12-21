# Align a model to measured 3D points

Use `register_landmarks` when you know where several features belong in space and need to solve the rotation and translation. For example, a fixture survey can locate a complete heat sink by the four corners of its base. Select the heat sink parts together to keep their spacing fixed. Leave the chassis out of the selection.

## Try a known placement

Search `discover_tools` for `align measured landmarks` or request the full schema with `{"name":"register_landmarks"}`. Send the following arguments over [MCP](agent-interfaces.md). With `feta serve`, wrap them in an object with `op` set to `register_landmarks` and the arguments in `args`.

```json
{
  "scene": {"version":1,"name":"Gauge","unit":"mm","parts":[
    {"name":"plate","shape":{"type":"box","size":[60,20,4]}}
  ]},
  "unit": "mm",
  "tolerance": 0.01,
  "pairs": [
    {"source":[-30,-10,2],"target":[60,-10,7]},
    {"source":[30,-10,2],"target":[60,50,7]},
    {"source":[-30,10,2],"target":[40,-10,7]}
  ],
  "checkpoints": [
    {"name":"plate","points":[[40,50,3],[50,20,3]]}
  ]
}
```

The three points on the top face determine a 90° turn about +Z and a translation of [50, 20, 5] mm. The two points on the underside test the resulting thickness and placement independently.

1. Inspect `pass`, `report.fit.maxErrorMm` and each row in `report.surfaces`. Each checkpoint must lie within tolerance of both the native triangles and the decoded Packed GLB.
2. Review `bakedParts`. Some rotations convert native parts to indexed meshes. Save the original source and request so you can refit a revised design. Selected parts retain float32 positions during packing, which can increase file size.
3. On success, pass the returned `scene` to `load` and use the returned `revision` as `ifRevision`. This replaces the live scene in one guarded change. The proposal itself leaves the scene and undo history unchanged. A failed tolerance check returns the measurements and withholds the scene.
4. After subsequent edits, use [`measure_surface_error`](spline-surfaces.md) with the saved checkpoints on the final GLB.

## Prepare measurements

- Use 3–512 corresponding world-space XYZ pairs. Match each `source` point on the original model to its measured `target` in the desired pose. Spread them over the object. Points can lie on one plane. Coincident, nearly collinear or ambiguous sets can leave orientation undetermined and are rejected.
- Each pair has equal weight. Feta minimises squared distances with one proper rotation and translation. It keeps scale fixed and includes every pair. Supply a positive `tolerance` for the maximum individual error. On a poor fit, check the units and correspondence order. `report.fit.errorsMm` follows input order. `worst.index` is zero-based and `deltaMm` is fitted minus target.
- Use `unit` for all pairs, checkpoints and tolerance. It defaults to metres and also accepts `mm`, `cm` and `in`. The input scene has its own [units](units.md). The returned scene uses metres. In millimetres, multiply a source column vector by `report.rotation` (three rows) and add `report.translationMm` to predict a target point.
- Omit `scene` to fit the live session. Supply `parts` as unique exact names or omit it to move the whole scene. Use `ifRevision` to guard against concurrent changes.
- Reserve separate target points for `checkpoints`. Supply up to 16 selected parts, one group per name, with up to 4,096 samples total. Each row reports the unsigned distance to the nearest triangle on that part. Use points on several faces and include features far from the fitted landmarks. These checks cover only the sampled locations. Omitting checkpoints checks the paired coordinates alone and leaves `surfaces` empty.

The solver needs known correspondences and physical scale. It cannot infer dimensions from a single photograph. Use [assembly mates](assembly.md) to maintain constraints across design revisions.

## Reproduce the heat sink comparison

The [example client](../examples/agents/register.py) uses Python’s standard library. It builds a 160 × 8 × 100 mm base and two banks of 15 fins. A synthetic survey supplies four base landmarks. The solver receives only the pairs and test points. After adopting the proposal the client checks all 31 solids for watertightness and volume, exports a Packed GLB and rechecks 24 independent corners on the base and two opposite fins.

```sh
cargo build --locked
python3 -B examples/agents/register.py target/debug/feta -o out/registered
python3 -B examples/agents/register.py target/debug/feta --baseline -o out/manual
```

Use new output directories. Inspect `request.json`, `report.json`, `scene.json` and `model.glb`. The manual comparison deliberately supplies the exact 27° rotation around [−1, 2, 3] and derives the translation from the landmark centroids. Its default Packed export is expected to exit with code 1 for missed tolerance. Code 2 indicates an error running the example.

| Placement and export | Worst corner error | Outside 0.010 mm | Packed bytes |
|---|---:|---:|---:|
| Known pose, default positions | 0.05663306 mm | 12 / 24 | 8,232 |
| Fitted pose, preserved positions | 0.00000854 mm | 0 / 24 | 19,084 |

The comparison starts from [main at 75f6b43](https://github.com/ollybarrow/feta/commit/75f6b43d77436c146b00cd21b409be0be331908f). The same manual placement also meets tolerance when each part explicitly sets `material.keep_positions` to true. With that setting the manual GLB and fitted GLB were byte-identical on the test machine. The new operation infers the pose, applies that precision setting and checks the proposed export in one call.

## Method

The solver uses [Horn’s unit-quaternion method](https://doi.org/10.1364/JOSAA.4.000629) (1 April 1987) with scale fixed to one. A symmetric eigensolve finds the best rotation, and the centroids determine translation. The fixed-scale point-to-point objective and RMS reporting follow the same convention as [Open3D 0.20.0](https://github.com/isl-org/Open3D/blob/v0.20.0/cpp/open3d/pipelines/registration/TransformationEstimation.cpp#L20-L44) (16 September 2026).
