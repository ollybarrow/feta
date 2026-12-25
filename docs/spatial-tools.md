# Spatial tools for AI agents

MCP and JSON Lines share ten read-only tools for inspecting the current scene. Use metres in world coordinates, with Y up. `sectionMm` and cutting sheet dimensions take millimetres. Supply `ifRevision` with the revision returned by the previous call to guard a measurement against edits.

## Inspect, select and measure

Start `feta serve` and send these lines in one session. For MCP, use each `op` as the tool name and its `args` as the arguments.

```jsonl
{"op":"load","args":{"scene":{"version":1,"name":"Spacing","parts":[{"name":"left","shape":{"type":"box","size":[0.02,0.04,0.01]}},{"name":"right","shape":{"type":"box","center":[0.023,0,0],"size":[0.02,0.04,0.01]}}]}}}
{"op":"inspect_geometry","args":{"ifRevision":1}}
{"op":"query_faces","args":{"part":"left","normal":[1,0,0],"ifRevision":1}}
{"op":"query_faces","args":{"part":"right","kind":"edges","limit":4,"ifRevision":1}}
{"op":"measure_between","args":{"a":"left","b":"right","ifRevision":1}}
{"op":"detect_interference","args":{"clearance":0.004,"ifRevision":1}}
```

The boxes have a 3 mm gap. The final call flags a pair within the 4 mm threshold. The measurements come from generated triangles. Expect some round-off from world-space float32 coordinates and tessellation.

- `inspect_geometry` returns the bounds, size, area, volume, volume centroid and welded topology of each part. Volume and centroid require closed, outward-oriented surfaces. These are signed mesh integrals and assume no self-intersections or overlapping shells. Open surfaces return `null` for both.
- `query_faces` groups adjacent triangles with matching normals into planar patches. Use `normal` with optional `maxAngleDeg` (default 1°), or `minAreaM2`. Use `kind: "edges"` for boundary and crease segments. Coincident mesh vertices are welded and flat diagonals disappear. Curves remain faceted. Follow `nextOffset` with `offset` to page through results. The default `limit` is 32, up to 128.
- `measure_between` reports the shortest surface distance, two witness points and the vector from the first to the second. To measure between features, set `featureA` and/or `featureB` to IDs from `query_faces` on parts `a` and `b`. Select the same part twice to measure between two of its features. IDs use the first triangle of each patch or the welded endpoints of an edge. They are stable across filters and paging within that part and revision. Query again after editing.
- To check [a gap on an export](surface-gap.md), pass `a`, `b` and `glbBase64` containing a base64-encoded static Feta GLB to `measure_between`. The result has `source: "glb"` and uses the named whole parts in the file. This works in an empty session and leaves the live scene unchanged. Session feature IDs are invalid for this query.
- `detect_interference` returns the total pair count and at most `limit` hits (default 32, maximum 128). `contact_or_crossing` includes touching triangles as well as intersecting surfaces. `containment` means a surface component lies inside a closed and consistently wound mesh. In this case the distance still measures the gap between surfaces. `within_clearance` indicates a positive distance less than or equal to the supplied threshold. `surfaceOnly` lists parts unsuitable as enclosing solids. The test assumes non-self-intersecting surfaces and oppositely wound cavities. It does not calculate penetration depth.

## Find space and inspect a section

```jsonl
{"op":"find_free_space","args":{"min":[-0.05,-0.03,-0.01],"max":[0.05,0.03,0.01],"size":[0.02,0.02,0.01],"clearance":0.002}}
{"op":"section_view","args":{"view":"front","sectionMm":0,"format":"svg"}}
{"op":"explain_model","args":{}}
```

- `find_free_space` returns a feasible `center` and `bounds` for an axis-aligned box. It reserves the specified clearance along all axes from the search region walls and from the bounding boxes of selected obstacles. With zero clearance, contact is allowed. It can miss openings in curved or hollow shapes. When looking inside a case, give its usable interior bounds and select only the internal obstacles. An empty scene can also be searched.
- [`panel_cut_sheet`](panel-cut-sheet.md) lays out different panels from one revision on a 1:1 DXF. It checks wall edges and spacing without moving the parts.
- [`drill_template`](drill-template.md) prints the circular through holes of a named profile extrusion at 1:1 on A4 or Letter paper. It checks native and Packed bores, labels the viewing side and tiles large panels.
- `section_view` draws actual triangle intersections. Set `view` to `front`, `side` or `top` for a slice at constant Z, X or Y. Choose SVG (default), PDF or DXF. The response contains an MCP file resource or a JSON Lines `dataBase64` payload. See [drawings](drawings.md) for sheet conventions.
- `explain_model` runs [assembly inference](mechanics.md) on the selected geometry. Review inferred joints, evidence, confidence and assumptions before simulating. Static parts can have no recognised mechanism.

These three tools, `inspect_geometry` and `detect_interference` take an optional `parts` array of unique exact names. Omit it for the complete scene.

## Compare rendered views

Pass the raw Base64 of a PNG as `referenceBase64` to `visual_compare`. Use the same `view` and `background` as a standard [preview](rendering.md). For example, call `preview` with `{"view":"top","size":384,"background":"transparent"}`, edit the scene, then pass the original PNG to `visual_compare` with `view` set to `top` and `background` to `transparent`.

The tool centre-crops a rectangular reference to a square and resamples it to a side between 64 and 768 pixels. It compares a fresh preview using premultiplied RGB and alpha channels on a 0–255 scale. `meanAbsoluteError` and `maxError` include every pixel. A pixel counts as changed if any channel differs by more than `threshold` (default 0). `changedBoundsPx` uses inclusive coordinates from the top left and is null for an exact match at the chosen threshold. Use geometric measurements to confirm real dimensions. The preview camera fits each scene automatically.

## Limits

The transport accepts requests up to 8 MiB. Section files are limited to 6 MiB before Base64 encoding. Face queries and feature selection support up to 300,000 triangles per part. Large spatial analyses support up to two million triangles. Pairwise queries cap the total potential triangle comparisons at 256 million after bounding-box rejection. Containment checks allow up to eight million triangle visits. If a budget is exceeded, select fewer parts, target individual features or simplify the geometry.
