# Export a 3MF assembly or a coloured PLY mesh

Use the same scene or snapshot as for [GLB and CAD exports](exports.md). The output extension selects the writer.

```sh
feta build examples/cart.json -o cart.3mf
feta build examples/cart.json -o cart.ply
```

## 3MF for slicers

Feta writes a [3MF Core](https://github.com/3MFConsortium/spec_core) package. A multipart model travels as one build item with named components, preserving their relative placement. Coordinates use millimetres. Feta maps `(x, y, z)` to `(x, -z, y)` to put Z up and keeps the world origin. Parts can start below the bed or outside its bounds. Place the assembly in your slicer or use [`feta print prepare`](printing.md) to position it on a configured bed.

For a prepared print plate, each copy of the assembly gets its own build item. Pass `--separate` to `print prepare` or `print slice` to make every selected part an independently placed build item.

Each part gets a base material with its name and sRGB display colour. Assign print materials in the slicer. The preview colour does not select a filament. Vertex colours, textures and lighting stay out of the package.

For a closed object, Feta joins identical positions at seams and orients each shell outward. Separate shells that touch along an edge keep independent vertex indices. Check nested cavities because a separately enclosed inner shell becomes solid. Feta exports open sheets as `surface` objects, separating them from solids within the same part. Some slicers ignore sheets or try to close them. Give sheets thickness in the source when you need a printable volume.

The exporter rejects ambiguous edges, degenerate triangles and shells that cannot be consistently oriented. It skips self-intersection, wall thickness and build clearance checks. Use [`feta manufacture`](manufacturing.md) to check the scene for thin walls, overhangs and topology issues. Inspect the sliced layers before printing.

## Import a 3MF model

Try a round trip with two copies of the calibration cube. Use new output directories.

```sh
feta print prepare examples/printing/calibration/cube.json --copies 2 -o plate
feta print estimate plate/plate.3mf
feta reverse plate/plate.3mf -o recovered
```

The reader expands printable build items and nested components, applies transforms and units, and gives repeated instances distinct names. It reads base material colours and colour groups. External models, texture resources and unsupported required extensions are rejected. Choose your [printer profile](printing.md) separately. Use [reverse](reverse.md) when you need editable geometry.

## PLY for mesh tools

Binary little-endian PLY preserves the Y-up coordinates in metres. Set the import scale explicitly in tools that assume millimetres. The file has one vertex table with float positions and normals, plus 8-bit red, green, blue and alpha channels. Feta multiplies the part colour by any vertex colours in linear space before converting RGB to sRGB. Alpha stays linear. Texture maps and material finish are omitted.

Faces use zero-based `vertex_indices` and a zero-based integer `part_id`. Header comments map each ID to its part name, with non-ASCII characters written as `\u{…}` escapes. Readers that ignore custom properties show a single mesh.
