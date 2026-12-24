# Equal gaps between parts

Place two shelves of different thicknesses so that all three openings are the same height. The top, base, back and both sides stay in place. The same operation works on sloped intake vanes where the shortest line between surfaces can run diagonally.

## Try it in Build station

From a checkout, build Feta and create an offline viewer of the [Loft bookcase](../examples/disassembly/loft.json).

```sh
cargo build --locked
feta="$PWD/target/debug/feta"
"$feta" visualize examples/disassembly/loft.json -o loft.html
```

1. Open `loft.html`. Choose **Z** for the front view, then **Measure → Equal gaps**. If you already have measurement marks, clear them first.
2. Tap **Base**, **Lower shelf**, **Upper shelf** and **Top** in any order. Use **+ Part** to reach hidden or narrow parts by name. Select a part again in the scene or remove its numbered label to exclude it.
3. Check **Y**. Numbers follow the spatial order along that axis. The dark end markers stay fixed. Choose **Space evenly**.
4. Toggle **Before** and **Preview**. The lower shelf moves up 101.4 mm and the upper shelf moves down 90.2 mm. The three leaders show where the mesh gaps were measured. Zoom or orbit if labels overlap.
5. **Save scene** downloads an editable preview in metres. **Save recipe** records the selection, axis and locks for a native rebuild. Escape returns to Measure and discards the preview.

## Verify a delivery

Use Python 3.10 or newer. Substitute the downloaded recipe for the [included one](../examples/disassembly/loft-row.json) to test your own picks. Use the original scene and a fresh output directory.

```sh
python3 -B examples/agents/space_row.py "$feta" examples/disassembly/loft.json \
  examples/disassembly/loft-row.json -o spaced
```

Drag the divider in `spaced/review.html`. In `spaced/report.json`, check `changedParts`, `nativeMm`, `deliveredMm` and `deliveredSpreadMm`. Spread is the largest adjacent gap minus the smallest. Each pair also has two closest points in `deliveredPointsMm`. Keep the recipe and `scene.json` with `model.glb`.

The [MCP client](../examples/agents/space_row.py) checks the schema, loads the source and exports its canonical JSON. It commits one [model recipe](model-recipes.md) in a revision-guarded transaction, compares parts against the original and exports JSON and GLB. It then calls `measure_between` once per adjacent pair on the GLB bytes. That is nine calls for four parts. Keep the original with the recipe because the file contains no source revision ID. The same recipe can also adapt to an intentional design change. Increase the lower shelf thickness from 42 to 51 mm and replay it in a new directory. Each opening shrinks by 3 mm to 347.4 mm.

## Use the tool directly

On a loaded scene, try these calls over [MCP or JSON Lines](agent-interfaces.md).

```jsonl
{"op":"discover_tools","args":{"query":"equal surface gaps","limit":1}}
{"op":"scene_distribute","args":{"parts":["Base","Lower shelf","Upper shelf","Top"],"axis":"y","spacing":"surface"}}
```

The proposal includes a validated scene and a `distribution` report with ordered `parts`, `axis`, signed `offsetsMm`, `beforeMm`, `afterMm` and `spreadMm`. The session stays unchanged. Omit `spacing` or pass `"center"` for the existing centre distribution. For a specific gap between just two parts, use [Surface gap](surface-gap.md).

### Compare the two modes

The bookcase is 1219.2 mm tall and 711.2 mm wide. Subtract the four panel thicknesses (60, 42, 24 and 42 mm) and divide by three to get **350.4 mm**. Equal centre spacing leaves one opening 18 mm smaller than the others.

For curved parts, reproduce the [20 mm intake edit](surface-gap.md#reproduce-the-intake-edit) and open `intake-gap/scene.json` with `feta visualize`. Choose **Duct vane 1 R** through **Duct vane 4 R** on **Y**. This new brief replaces the 20 mm opening with three equal gaps. Keep the earlier scene if the 20 mm requirement still applies.

To compare, run each mode on the same original scene, adopt the returned scene with `load`, export a GLB and measure the three neighbour pairs on that file. Values below are in mm.

| Four selected parts | Starting gaps | Centre spacing, spread | Surface spacing, each gap | Surface spacing, spread |
| --- | --- | ---: | ---: | ---: |
| Loft panels | 249, 542, 260.2 | 18.000 | 350.400 | <0.001 |
| Caldera right vanes | 20, 7.941, 13.966 | 0.021 | 13.969 | <0.001 |

For comparison, `scene_stack` takes the start and axial clearance as inputs. You can compute 350.4 mm for flat shelves by hand. For the same four vanes in increasing Y order, use `start: 0.091049999` and `gap: 0.004683336` in metres to divide the space between projected bounds. That leaves a 0.810 mm spread in the actual surface gaps. Both ends stay fixed in the surface solution without supplying either dimension.

The [browser test](../tests/disassembly/row_browser.py) covers the Loft example, touch, mouse, keyboard and replay. Run it with `python3 -B tests/disassembly/row_browser.py "$feta"` after installing [Playwright and Chromium](disassembly.md#present-and-edit-a-model).

### Method and limits

- Choose 3–12 explicit parts and a world axis. The combined limit is 32,000 triangles. Feta orders the parts by their bounding box centres and translates only the inner parts along that axis.
- Each pass measures the closest triangle pairs, then reallocates axial space while preserving the total. Curved parts can start with overlapping projected bounds if the nearest points still have a forward gap. The final bounds must fit in order. Insufficient room, ambiguous overlaps, search limits or failure to converge within 64 passes can prevent a solution.
- The solver targets 0.0001 mm spread before rebuilding. Native verification allows 0.002 mm after rebuilding. The example client allows 0.1 mm spread on delivery and 0.1 mm change per gap from native to GLB. Preview and native searches have separate work limits. Verify before using a preview for fabrication.
- These are unsigned distances between adjacent meshes at rest. Check other neighbours, containment, interference and the motion path separately. Zero clearance provides no safety margin.

The bookcase adapts the dimensions of the public [3D Builds brief](https://claude.com/resources/articles/claude-3d-builds) using original geometry. For related CAD operations, see [Onshape linear patterns](https://cad.onshape.com/help/Content/PartStudio/linear_pattern.htm) for repeated positions and [evDistance](https://cad.onshape.com/FsDoc/library.html#evDistance-Context-map) for closest points. The measurements above compare Feta operations.
