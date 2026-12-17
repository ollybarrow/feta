# Check model scale

Run `check_scale` before printing or exporting. It measures the world-axis bounding box of the generated triangles. The check leaves geometry and session history untouched.

For a [scene](units.md) with a part named `base` measuring 100 × 10 × 60 mm, check the intended dimensions within 0.05 mm.

```sh
feta units scene.json --part base --unit mm --expected 100 10 60 --tolerance 0.05
```

The CLI prints a JSON report and exits nonzero on a mismatch. Omit `--part` to measure the whole scene. Use the same check with [JSON Lines or MCP](agent-interfaces.md) on the current revision.

```jsonl
{"op":"put","args":{"part":{"name":"base","unit":"mm","shape":{"type":"box","size":[100,10,60]}}}}
{"op":"check_scale","args":{"part":"base","unit":"mm","expectedSize":[100,10,60],"tolerance":0.05,"ifRevision":1}}
```

The check's `unit` sets the measurement and comparison unit. Choose `mm` (default), `cm`, `m` or `in`. The original scene's input unit is independent and defaults to metres.

- `bounds` gives the low and high XYZ corners. `size` gives the full spans. `sizeM` and `sizeMm` always give metres and millimetres respectively.
- With `expectedSize`, `delta` is measured minus expected. `pass` requires the absolute error on every axis to fall within `toleranceByAxis`. The default allowance is 0.001% of each expected length for float32 rounding. Supply `tolerance` for a single absolute allowance on all axes. Zero requires exact equality. Rotated or tessellated geometry may have different spans from its design dimensions.
- Without `expectedSize`, `pass` is `null`. A largest span below 0.1 mm or at least 10 m triggers an advisory warning. Supply a reference to verify scale.

When a check fails and one supported unit conversion explains all three lengths within 1%, inspect `possibleUnitMismatch` and `suggestedMultiplier`. For example, omitting `unit` on the original 100 × 10 × 60 box above produces a 100 m span. The report suggests multiplying lengths by 0.001. Confirm that the source numbers are in millimetres before reloading them with `"unit":"mm"`. Do not apply a second conversion to geometry already stored in metres.
