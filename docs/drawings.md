# Engineering drawings and sections

Use `feta draw` with an editable scene or snapshot and a new output path. For example, run these commands from the repository root with the current CLI on your PATH.

```sh
feta draw examples/cart.json -o cart.pdf
feta draw examples/cart.json --view side -o side.svg
feta draw examples/cart.json --view front --section-mm 0 -o centre.dxf
```

The default `sheet` places the top view above the front view and the right side beside it. All three share a scale. The drawing shows overall dimensions in millimetres from the indexed geometry. PDF and SVG use landscape A3 paper, including for a single view. Read the dimension labels to check size. The drawing fits the page automatically. For marking holes on a physical panel, ask the agent for a [full-size drill template](drill-template.md).

| View | Horizontal | Vertical | Section plane |
| --- | --- | --- | --- |
| `front` | X | Y | Z |
| `side` | −Z | Y | X |
| `top` | X | −Z | Y |

## Take a section

`--section-mm` intersects the triangles with a plane at a signed world coordinate in millimetres. It defaults to `front` and requires a single view. For example, `--view top --section-mm 25` cuts 25 mm above Y = 0. A plane through a flat cap gives its perimeter. A plane that misses the geometry or only touches a point produces an error. A section’s dimensions measure the cut itself.

Projected views show visible boundaries, silhouettes and sharp folds. Feta clips occluded lines and suppresses coplanar triangle diagonals. All surfaces count as opaque. Curves follow the sampled mesh. Overlapping parts can leave gaps at joins because the drawing does not compute solid unions. For a complex model, try a section or [simplify a copy](exports.md#control-each-stage-separately).

## Choose the right DXF

- **Single view** — `feta draw scene.json --view front -o front.dxf` writes only LINE entities at 1:1 in millimetres, preserving the projected origin. For a cutting profile, use a section and inspect the result for open or overlapping contours. Feta does not offset for kerf or generate a toolpath.
- **Sheet** — `feta draw scene.json -o sheet.dxf` writes an annotated A3 layout in paper millimetres. Dimensions are lines and text. Use this for reference.

The ordinary [export commands](exports.md), including `feta build scene.json -o model.dxf`, select **front** for DXF and **sheet** for SVG and PDF. MCP and JSON Lines use the same defaults for `dxf`, `svg` and `pdf`. To specify a view or plane, use `draw` or the Rust API, for example `feta::drawing::encode(&session.meshes(), "dxf", "side", Some(25.0))`.
