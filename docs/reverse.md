# Reverse engineering a static model

`feta reverse` converts a mesh file to a self-contained, editable Feta scene. It infers geometry directly from triangle positions and connectivity. Part names are handles only. You can edit a profile, change a repetition count or transform a retained mesh. The result is one possible construction of the shape. The original design history and manufacturing constraints cannot be deduced uniquely.

For STEP or IGES input use [the optional CAD bridge](cad-import.md). For example, `feta reverse part.step --tolerance-mm 0.1 -o recovered` converts the geometry before fitting. Use `feta cad import part.step -o scene.json` to skip the extra fitting pass.

## Change eight repeated heads to twelve

From a release build, generate a small pulley and pass only the exported triangles to the reverse engineer.

```sh
mkdir -p out
feta=target/release/feta
"$feta" build examples/reverse/pulley.json -o out/pulley.glb
"$feta" reverse out/pulley.glb -o out/recovered
"$feta" parametric out/recovered/snapshot.json out/recovered/parameters.json \
  --set p003.count=12 -o out/twelve.json
"$feta" build out/twelve.json -o out/twelve.glb
```

The first two parts have closed lathe profiles. The third part is a radial pattern. The parameter changes only its copy count. Use a new output directory for every reconstruction. Plain `feta build out/recovered/scene.json -o out/replay.glb` recreates the unedited output.

## Read the results

| File | Purpose |
| --- | --- |
| `scene.json` | Native parts with world-space coordinates in metres and embedded materials. No original file is needed for rebuilding. |
| `snapshot.json` | The same scene with any inferred mechanical groups. Use with `feta init`, `parametric` or `build`. |
| `parameters.json` | Generated [dimension plan](parameters.md). Inspect the parameter names and preserve a clean copy for each edit. |
| `report.json` | Counts, assembly hypotheses, per-part dimensions, controls, sampled gaps in mm and retention reasons. |
| `model.glb` | Verified Packed reconstruction. Use `feta build` with `--standard` for a separate core glTF export. |

Look up each handle under `report.parts[].controls` before changing it. Ordinals like `p003` follow import order. For a box, x, y and z are full dimensions in metres. For an ellipsoid they are radii. Revolved profiles accept radius and axial scale factors. Sweeps accept radius factors. Patterns take integer counts from 1 to 256. Section lofts expose the actual station points in the scene.

For wheels with repeated radial spokes, a shared control such as `wheel1.spokeScale` changes the spoke radii together. Check the inferred members before applying it. With a snapshot you can add a paint operation on `role:spokes` to the plan's `edits`. Run [mechanical understanding](mechanics.md) on the rebuilt GLB to infer and verify motion after the edit. Geometry edits can invalidate clearances or connections.

## How the fit is checked

For each body Feta tries boxes, ellipsoids, elliptical sweeps, turned profiles, section lofts and circular arrays. A candidate must regenerate, match the surface area within 0.5%, and pass orientation and distance tests. Distances are sampled in **both directions** at every vertex and triangle centre. Texture-mapped lathes must also match seam direction, UVs, normals and connectivity. Uncertain surfaces stay as indexed geometry. A large retained body uses a compressed `mesh_buffer` with an editable origin, per-axis scale and offset.

The default fit tolerance is 0.1 mm, capped at 0.2% of the longest part dimension. Use `--tolerance-mm 0.02` to request a tighter fit. Feta reopens the Packed export, measures its surfaces against the input and preserves float positions on parts where quantization would exceed the budget. The report separates the maximum native fit gap from the final Packed gap. A stricter tolerance can retain more triangles and increase file size. These are sample measurements. They do not certify watertightness, continuous maximum deviation or fit for fabrication.

## Input choices

- **GLB** accepts self-contained static glTF 2.0, including Standard and Packed. Nested transforms are flattened. Use one material per mesh instance. Base color factors are converted to 8-bit sRGB, PNG textures remain embedded and normal map tangents are regenerated. Unsupported materials, animation, skinning and external resources can cause explicit errors.
- **OBJ** uses metres. Vertex positions, normals, UVs, object and group boundaries, triangle faces and planar convex polygons are supported. Use GLB for artwork, vertex colors and material libraries.
- **STL** uses millimetres and accepts ASCII and binary triangles. Color attributes are unsupported. Input axes are preserved in both mesh formats. Orient vehicles Y-up for mechanical grouping.
- **3MF** imports printable build items from a [3MF Core package](printing-formats.md#import-a-3mf-model). Run `feta reverse model.3mf -o recovered` to fit editable parts. Feta applies component and build transforms and converts the declared units and Z-up axes to Y-up metres. To prepare the mesh directly, use [`feta print prepare model.3mf -o plate`](printing.md).
- **Disconnected parts** can be separated with `--split` on single-primitive triangle lists. The split uses coincident vertices. It may separate a repeat pattern into individual bodies. Try ordinary recovery first. A connected welded mesh cannot be automatically partitioned into arbitrary moving parts.

The CLI reads up to 256 MiB. Native scenes support at most 512 parts, 1 million vertices and 8 MiB of scene JSON. For larger jobs isolate the assembly of interest. For an agent connection see [MCP and JSON Lines](agent-interfaces.md).
