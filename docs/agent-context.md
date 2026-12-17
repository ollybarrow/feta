# Keep scene context small

Use `scene_context` over [MCP or JSON Lines](agent-interfaces.md) to read a page of measurements. Use `visual_review` with `compact:true` to keep only the part rows relevant to a visual check. Both operations leave the scene and undo history unchanged.

## Look up a few parts

These examples use the same session. Start a fresh `feta serve` process and send each line in order. In MCP, pass each `args` object to the named tool.

```jsonl
{"op":"load","args":{"scene":{"version":1,"name":"Slide","unit":"mm","parts":[{"name":"cover","shape":{"type":"box","center":[30,-28,9],"size":[12,16,2]}},{"name":"rail","shape":{"type":"box","center":[31,-19,7.5],"size":[32,2,5]}}]}}}
{"op":"scene_context","args":{"ifRevision":1,"parts":["cover"]}}
```

The cover's measured centre is `[30,-28,9]`, and its size is `[12,16,2]` in mm. Look at `scenePartCount` for the full scene count and `total` for the number of matching rows. To retrieve exact editable data for a part, use `inspect` with its name. To see how parts relate, use [spatial measurements](spatial-tools.md).

- **Scope.** Supply exact, distinct names in `parts` or omit it for all parts. An unknown name is an error. To inspect a proposal without loading it, pass the editable `scene` object. The returned `revision` always identifies the active session.
- **Measurements.** `center` and `size` describe the world-axis bounding box of referenced mesh vertices in XYZ order. Lengths use `unit`, one of `mm` (default), `cm`, `m` or `in`. Each scene keeps its own [input units](units.md). Values are rounded to six significant figures for reading. Use [check_scale](check-scale.md) for dimensional acceptance.
- **Paging.** Read `parts` in name order. While `truncated` is true, repeat the same request with `offset` set to `nextOffset` and keep the same `ifRevision` to catch concurrent edits. Each page stops at `limit` (1–100 rows, default 12) or `maxBytes` (1,024–65,536 bytes, default 4,096), whichever comes first. `partsBytes` counts the UTF-8 bytes of the compact JSON array including brackets and commas. Report metadata, whitespace added by clients and transport envelopes are outside this budget.

## Compare an earlier model

Use the slide above as the active scene. Pass a complete earlier scene as `baseline`. This example compares only the cover.

```jsonl
{"op":"scene_context","args":{"ifRevision":1,"parts":["cover"],"baseline":{"version":1,"name":"Slide","unit":"mm","parts":[{"name":"cover","shape":{"type":"box","center":[19,-28,9],"size":[12,16,2]}}]}}}
```

The `modified` row lists `shape` in `changedFields`. Its `before.center` and current `center` show 11 mm of travel.

- A baseline enables `changesOnly` by default. Set it to false to include unchanged parts. `counts` includes every category present in the selected scope, even if omitted from the page.
- Names are matched exactly across both scenes. A rename appears as a removal and an addition. Removed rows keep measurements under `before`. `orderChanged` reports whether the common parts in scope changed relative order, which can affect tied depths.
- Feta compares the parsed source fields `shape`, `color` and `material` after unit conversion, before rounding any measurements. Appearance or internal geometry can change even if the bounds stay identical. Source details such as textures and mesh arrays are omitted.

## Focus a visual check

After loading the [panel example](../examples/vision/panel.json) into a fresh session, try this [visual review](visual-review.md).

```jsonl
{"op":"visual_review","args":{"ifRevision":1,"compact":true,"images":false,"frameWidthM":0.128,"target":[0,0,0],"point":[188,184],"requiredParts":["status"]}}
```

The cover blocks the status light. The report keeps the two relevant part rows and reports `omittedParts:19`. The full image still determines the verdict, measurements and findings.

Compact mode preserves rows for required parts, point and region selections, issue subjects, primary blockers, reported weak contrast pairs and owners of reported reference differences. The table can be empty when nothing matches. Set `compact:false` (the default) for all rows. Image delivery is independent, so set `images:false` to omit the PNG.
