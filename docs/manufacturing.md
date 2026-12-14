# Check a model before printing

Run `manufacture` on a valid editable scene in the intended print orientation. Invalid shapes and collapsed triangles fail scene validation before analysis. The default check uses a minimum wall thickness of 0.8 mm and a maximum overhang of 45° from vertical. Set both to match your material, printer and slicer profile.

```sh
mkdir -p out
feta manufacture examples/cart.json --wall-mm 1.2 --overhang-deg 50 > out/check.json
feta manufacture examples/cart.json --repair out/checked-cart.json > out/repair.json
feta build out/checked-cart.json -o out/checked-cart.stl
```

A completed inspection returns JSON. Read `pass` and each part’s `issues` before using the output. A failed check can still produce a file. Command errors such as invalid input, an unsupported threshold or a conflicting output path have a nonzero exit status.

To check the geometry after scaling and placement, run [`feta print estimate`](printing.md) with your intended profile. For example, `feta print estimate examples/cart.json --scale 0.15 --orientation auto` reports the selected orientation, wall and overhang checks and material estimates. Use `print prepare` with the same options and `-o NEW_DIR` to inspect cross-sections in `layers.html`.

## Read the report

- **Surface integrity.** Feta joins identical coordinates within each part for analysis, so hard normals and texture seams do not create false openings. `watertight` requires two faces per edge, one connected face fan at each vertex and no duplicate triangles. `orientation_ok` separately checks winding across shared edges, orientability and the sign of each closed shell’s volume. Counts include boundary edges, non-manifold edges and vertices, duplicate faces, inconsistent edges, inverted shells and zero-volume shells.
- **Wall thickness.** Feta casts inward rays from up to 2,048 triangle centres per part at regular intervals in triangle order. It measures the first hit when the hit normal’s dot product with the ray direction is at least 0.25. `min_wall_mm` is the smallest sampled distance. `thinnest_face` is its zero-based triangle index and `thinnest_segment_mm` gives both endpoints in world coordinates. Compare `thin_samples`, `opposing_hits` and `samples`. A part with topology or winding issues, no opposing hits or an exhausted traversal budget gets `wall_unverified`. If Feta cannot measure a wall, `min_wall_mm` is `null`.
- **Overhangs.** The lowest referenced Y in the scene sets the common build plate. Feta ignores triangles on that plane and checks downward-facing surfaces above it. Vertical walls measure 0° and horizontal undersides measure 90°. `overhang_faces` and `overhang_area_mm2` count surfaces steeper than the specified limit. The allowed range is 0–90°. An overhang can already have support from another part.

## Repair a copy

`--repair` requires a new `.json` path. Feta removes duplicate triangles, welds coincident vertices on indexed meshes and corrects winding on orientable manifold components. It tries to cap simple planar boundary loops of up to 12 edges, with at most 16 loops per part. A cap must lie on a supporting plane with the rest of the part on one side. Feta keeps caps only when the whole part closes without non-manifold edges, pinched vertices or zero-volume shells. These limits count edges, so inspect intended openings even on large parts.

Unchanged primitives keep their editable parameters. Changed parts become indexed meshes with recomputed normals, which can change shading. Feta retains the original part if a weld would lose UVs or vertex colours, or if the rebuilt part fails validation. Inspect `repair.changes` for edits and skipped repairs. Feta rereads and checks the new scene before publishing it. The top-level report describes that copy and `before` records the input findings. Snapshot input produces an ordinary scene without history or semantic groups. The scene must fit the normal Feta input budgets and at most 2,000,000 triangles.

Checks apply separately to parts. The `manufacture` command does not test self-intersections, infer cavities from nested shells, fuse overlapping bodies, thicken walls or build supports. Sampling can miss local thin spots. Inspect the repaired geometry, scale, openings and layer preview in your slicer before printing.
