# Modelling tools

Use [`model_recipe`](model-recipes.md) to combine the scene tools below with [four native part generators](assembly-recipes.md). Share parameters across steps, protect approved parts with `lockParts` and commit a checked assembly in one transaction.

Use [`register_landmarks`](landmark-registration.md) to solve a group’s rotation and translation from matching XYZ measurements. Supply separate surface checkpoints to verify the proposed geometry before `load`.

Use [`sweep_tube`](sweep-tube.md) to route a hollow pipe through 3D corners. Set a common bend radius or give each corner its own. Inspect the straight lengths and bend angles before adopting the part with `put`.

Use [`revolve_profile`](revolve-profile.md) to turn a dimensioned cross-section through 360 degrees. Provide radii at the corners and a surface tolerance in mm. Review the measured native lathe before applying it with `put`.

Use [`extrude_profile`](profile-extrusion.md) to make a native solid from a dimensioned outline and through cuts or a resolved sketch. Both this tool and `fit_surface` return a proposed `part` for `put`.

Use [`fit_surface_sections`](section-drawings.md) to loft a spline through calibrated drawings of different sections. Each image gives a stroke or filled profile at one station. For a closed part with two measured faces, use [`fit_solid_sections`](solid-sections.md).

Use [`fit_surface_views`](fit-surface-views.md) for two to eight calibrated views of the same surface. Supply dot images or matching pixel grids. Inspect parallax and reprojection errors before accepting a fit.

Use [`fit_surface`](spline-surfaces.md) to turn a rectangular grid of XYZ measurements into an editable curved part. Verify the delivered triangles with `measure_surface_error`.

Use the `scene_*` tools to try an edit before applying it. Each returns a validated `scene`, the session `revision` and a list of `bakedParts`. The live scene and undo history stay unchanged. Pass the returned `scene` to another modelling tool to continue editing, or call `load` with that scene and the original `ifRevision` to adopt the result.

## Try a layout

Start `feta serve` for JSON Lines or use the same tool names and arguments over [MCP](agent-interfaces.md). Inspect the catalogue with these requests.

```jsonl
{"op":"discover_tools","args":{"group":"modelling","details":true}}
{"op":"discover_tools","args":{"name":"scene_mate"}}
```

Each full input schema includes a runnable `examples[0]` with a small scene. Remove the `scene` field to work from the active session, and adjust any part names. On a fresh connection, try this example.

```jsonl
{"op":"load","args":{"ifRevision":0,"scene":{"version":1,"name":"Housing","parts":[{"name":"base","shape":{"type":"box","size":[0.12,0.01,0.06]}},{"name":"cap","shape":{"type":"box","size":[0.04,0.01,0.03],"center":[0,0.02,0]}}]}}}
{"op":"scene_mate","args":{"parts":["cap"],"reference":"base","axis":"y","side":"max","gap":0.002,"ifRevision":1}}
{"op":"inspect","args":{"name":"cap"}}
```

The proposal places the cap centre at Y ≈ 0.012 m, leaving 2 mm above the base. The inspection still reports Y = 0.02 m. To adopt the proposal, pass the second reply’s `result.scene` as `load`’s `scene` and set `ifRevision` to 1. If the revision has changed, inspect the new scene first. Check clearances with [spatial tools](spatial-tools.md) after adoption.

## Arguments and geometry

Lengths use metres unless the field name ends in `Mm`, which denotes millimetres. Vectors are [X, Y, Z] with Y up. `axis` takes `x`, `y` or `z`. When available, `parts` is a nonempty list of unique, exact names. An optional selection defaults to the entire scene in source order. Every tool starts from a nonempty scene.

Layout uses world-axis bounds of the referenced mesh vertices at float32 precision. Curves follow their tessellation. Mating, dropping and packing use bounding boxes and can leave air gaps around concave or curved geometry. They do not establish persistent constraints. Use [assembly tools](assembly.md) for constraints.

### Transform a selection as one group

| Tool | Behaviour |
| --- | --- |
| `scene_translate` | Move by `offset`. |
| `scene_rotate` | Turn by right-handed `degrees` around a nonzero `direction` through `pivot`. Defaults to the group centre. |
| `scene_scale` | Multiply lengths and distances from `pivot` by a positive `factor`. Defaults to the group centre. |
| `scene_mirror` | Reflect across `axis` = `plane`. Supply `copyPrefix` to keep originals and add reflected copies. |
| `scene_fit_box` | Preserve proportions and maximise size inside `size`. Place the group centre at `center`, defaulting to the origin. |
| [`scene_fit_fasteners`](fit-fasteners.md) | Fit stock bolts and nuts through matching holes, optionally [recess both ends](flush-fasteners.md) and check the native and Packed geometry. |
| [`scene_fit_keyholes`](fit-keyholes.md) | Hang a vertical panel on named screws. Check head entry, shank travel and seated overlap and return a mounting plan. |
| [`scene_fit_geared_rocker`](fit-geared-rocker.md) | Fit a spur pair, eccentric bore, rocker, rod and studs together on three fixed pins. Return measured gaps and a coupled animation. |
| [`scene_fit_linkage`](fit-linkage.md) | Solve a crank length for a requested rocker swing. Fit five parts on fixed pins, verify all six bore gaps and return a rigid motion plan. |
| [`scene_fit_gears`](fit-gears.md) | Fit two spur gears to fixed circular pins. Return editable extrusions, verified bore gaps and a motion plan with tooth clearance checks. |
| [`scene_fit_shelf_pins`](fit-shelf-pins.md) | Drill both sides and seat supports under 1–4 shelves. Return checked bores and shelf adjustment steps. |
| [`scene_fit_cross_laps`](fit-cross-laps.md) | Interlock perpendicular boards with opposed slots, then refit one board and its mates on the live grid. |
| [`scene_fit_dados`](fit-dados.md) | Cut matching grooves in one or two box panels for 1–12 shelves or dividers. Return editable extrusions and verified joint dimensions. |
| [`scene_fit_template`](fit-template.md) | Use one rectangular panel to calibrate an angled template, add or revise openings and check the exported walls. |
| [`scene_thicken`](thicken.md) | Add or revise a wall behind measured spline faces. Keep the grid editable and verify the native and exported solids. |
| [`scene_split_panel`](split-panel.md) | Divide rectangular stock into 2–16 keyed strips that fit flat. Preserve through cuts and check assembled gaps. |
| [`scene_fit_hatch`](fit-hatch.md) | Cut an access opening for a group of parts, fit the matching lid and bolts, and return a service motion plan. |
| [`scene_fit_vents`](fit-vents.md) | Cut or refit editable slots in one panel. Check added open area and spacing around holes, edges and named parts. |
| [`scene_fit_pockets`](fit-pockets.md) | Fit blind recesses for named inserts on either face. Keep the initial panel and recipe to revise the baked mesh. |
| [`scene_fit_opening`](fit-opening.md) | Fit a through cut in a box or profile to the full silhouette of `fromPart`. Check the requested `clearanceMm` in projection and on the native and Packed meshes. |
| [`scene_transfer_holes`](transfer-holes.md) | Cut a mounting pattern into one box or profile from circular bores on named `fromParts`. Preserve the other cuts and check the open radius through the plate. |
| [`scene_extend`](extend-part.md) | Change one shank length, extrusion depth or box thickness by signed `byMm`. Keep the head, sketch or named box face fixed. |
| `scene_resize` | Stretch each axis independently to `size` around the group centre. Requires three nonzero spans. |

### Arrange parts

| Tool | Behaviour |
| --- | --- |
| `scene_align` | Move each part’s `mark` (`min`, `center` or `max`) along `axis` to coordinate `at`. |
| `scene_place` | Move a group’s fractional `anchor` to `target`. For instance, [0.5, 0, 0.5] selects the bottom centre. Default is the centre. |
| [`scene_fit_clearance`](fit-clearance.md) | Shift selected parts independently by up to `maxMoveMm` for a minimum `clearanceMm` from every neighbour. Verify the native and Packed gaps. |
| `scene_mate` | Centre selected parts as a group on the `min` or `max` side of the stationary `reference` along `axis` with optional `gap`. |
| `scene_distribute` | Space at least three centres evenly along `axis`. Use [`spacing: "surface"`](equal-gaps.md) for equal adjacent gaps between 3–12 named parts. Both modes keep the ends fixed. |
| `scene_stack` | Stack along positive `axis` in selection order from `start` with optional `gap`. |
| `scene_snap` | Round each centre to the nearest grid location defined by XYZ `spacing` and optional `origin`. Half steps round away from the grid origin. |
| `scene_pack` | Fit upright boxes on an XZ `bed` [width, depth] from low corner `origin`, using optional `gap` between parts. The descending-depth shelf heuristic ignores unselected parts and can fail even if another arrangement would fit. |
| `scene_explode` | Scale vectors from `pivot` to each centre by `factor`, keeping dimensions fixed. Defaults to the group centre. |
| `scene_drop` | Lower a group vertically onto the highest stationary support below it or the `floor`, default Y = 0. Reject existing bounds overlap. |

### Build arrays

Counts include the first instance. Array copies append `_2`, `_3` and so on to each original name. Conflicting names fail the operation.

| Tool | Behaviour |
| --- | --- |
| `scene_clone` | Copy a selection with a name `prefix` and optional `offset`. |
| `scene_linear_array` | Place `count` instances at successive multiples of `step`. |
| `scene_radial_array` | Rotate `count` instances around `pivot` and `direction` at equal angles over a full circle. |
| `scene_grid_array` | Fill `rows` and `columns` in row-major order using independent `rowStep` and `columnStep` vectors. |
| `scene_path_array` | Move the group centre to the first of the path’s `points`, then space `count` instances by arc length through the last point. Orientation stays fixed. |

### Organise and finish

| Tool | Behaviour |
| --- | --- |
| `scene_rename` | Apply the `names` map simultaneously, including swaps. |
| `scene_reorder` | Put selected names first in the supplied order. Others retain relative order. |
| `scene_extract` | Return selected parts as a new scene with the requested `name` and return unselected parts in `remainder`. |
| `scene_merge` | Append the scene in `other` with optional `prefix` and `offset`. |
| `scene_filter` | Keep parts matching all supplied conditions. Use case-sensitive `contains`, a `shape` type or `minSpan` on the longest dimension. Set `invert` to keep the complement. |
| `scene_deduplicate` | Keep the first selected part in scene order for each exact shape, colour and authored surface combination. |
| `scene_bake` | Convert selected geometry to indexed meshes, keeping authored attributes. |
| `scene_join` | Combine selected triangles into one mesh under `name`. Requires matching authored finishes and attribute channels. No welding or boolean union occurs. |
| `scene_envelope` | Add a box named `name` around the group with optional `padding` on each face. |
| `scene_material` | Replace [surface settings](materials.md) with `material` and optionally override `color`. An empty material object resets the surface. |
| `scene_transfer_finish` | Copy authored colour and surface settings from a `reference` part. |
| `scene_gradient` | Set part colours by centre along `axis`, interpolated in sRGB from `from` to `to`. Both are `#RRGGBB` strings. |

## Limits

Translations and uniform positive scaling retain native shapes. Other transforms can convert shapes to editable indexed meshes. `bakedParts` lists converted part names, including source names during joins. Keep the original scene for editing primitive dimensions. Mesh reflections reverse triangle winding and transforms update explicit normals. Procedural finishes regenerate when the scene loads.

The output must pass scene decoding and full mesh generation, including the 512-part and 1,000,000-vertex limits. Each scene must fit inside the 8 MiB input budget with 1 KiB reserved for the request envelope. Check the total size of a composed request before sending it. Changes to names and geometry do not update external CAD files, motion plans or assembly references.
