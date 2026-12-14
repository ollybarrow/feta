# Import STEP and IGES

Follow the [CAD setup](cad.md) to install Open CASCADE for the optional CAD commands. Use a new output path. This example opens a plate in Feta, checks its size and creates a GLB for inspection.

```sh
feta cad import plate.step --tolerance-mm 0.1 -o plate.json
feta inspect plate.json
feta build plate.json -o plate.glb
```

The reader accepts `.step`, `.stp`, `.iges` and `.igs`. It reads geometry embedded in one file. Save assemblies with embedded components before importing. Feta flattens instances to their world positions in metres, preserves the source axes and uses STEP product names where available. Repeated names receive numbered suffixes. Feta's own triangular IGES patches are grouped by level. For an IGES body of up to 2,048 trimmed faces, the importer tries to join shared edges within 0.00001 mm before meshing. It accepts the result only for a single valid closed shell that retains every face. Check orientation if the original design uses Z up. Use [print estimate](printing.md) to check the tessellated body before slicing.

## What stays editable

- A full axis-aligned box, sphere or straight circular cylinder can become a native box, ellipsoid or lathe. Feta checks the solid's surfaces and volume before replacing it. A bored block, for example, retains its hole in a mesh.
- Other solids and sheets become indexed triangles with surface normals. Larger meshes use the compressed `mesh_buffer` representation. Keep the original CAD file for exact curves, geometry beyond the sampled surface, source features, mates and materials.
- To infer additional editable shapes and parameters, run `feta reverse plate.step -o recovered`. Review the [reconstruction report](reverse.md) and compare measurements before relying on the result. The report compares the reconstruction with the imported triangles.

`--tolerance-mm` is a sampling target in millimetres, from 0.00001 to 1000, with a default of 0.1. Smaller values usually produce more triangles. Increase it if conversion exceeds the scene limits of 512 parts, one million vertices or 8 MiB of JSON. The kernel accepts up to 256 MiB of input and has a five-minute time limit. A tighter sampling target cannot guarantee manufacturing accuracy.

Run `python -I tests/cad_import.py` from the repository root with the CAD environment's interpreter to check the import kernels independently.
