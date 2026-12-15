# Manufacturing tolerances

Check whether the widest pin will slide through the narrowest sleeve, then measure the exposed length with a shim installed. The [sample plan](../examples/tolerance/plan.json) also checks a press fit and a screw hole in the [sample scene](../examples/tolerance/scene.json).

```sh
feta tolerance check examples/tolerance/scene.json examples/tolerance/plan.json
feta tolerance build examples/tolerance/scene.json examples/tolerance/plan.json -o fit-samples
```

Use a new output directory. Open `tolerances.csv` for a dimensional inspection sheet or `report.json` for the input dimensions, limits and reasons for each failure. The build includes the adjusted native `scene.json`, `model.glb` and `preview.png`. **Rebuild from the saved `source.json` and `plan.json`** to avoid applying the same compensation twice.

| Sample check | Worst-case range in mm | Interpretation |
| --- | ---: | --- |
| Sliding sleeve | 0.18558 to 0.32558 | Positive clearance even across the flats |
| Pressed dowel | −0.070 to −0.030 | 0.030 to 0.070 mm of interference |
| Spacer screw | 0.350 to 0.500 | Clearance relative to a basic M3 diameter |
| Exposed pin | 5.76 to 6.22 | Pin length minus sleeve height and shim |

To reproduce a failure, raise the sliding check's `min_clearance_mm` to `0.2`. The nominal gap is about 0.246 mm, but the tightest pair falls short. Its entry in `results` has `pass: false` and explains the failure in `issues`. The overall `pass` is true when every requested check passes. The report lists failures in `warnings`. Malformed plans and impossible geometry edits are errors.

## Define a dimension

The scene uses metres with Y up. All plan and report lengths are **millimetres**. A plan can use native parts, independent measurements or both.

```json
{
  "version": 1,
  "dimensions": {
    "hole": {"part": "Sleeve", "feature": "bore", "minus_mm": 0.04, "plus_mm": 0.06},
    "pin": {"nominal_mm": 8, "tolerance_mm": 0.02}
  },
  "fits": [
    {"name": "Check pin", "kind": "sliding", "hole": "hole", "shaft": "pin", "min_clearance_mm": 0.08}
  ]
}
```

Use a positive `nominal_mm` for a literal size, or give a part name and a feature. Names match exactly.

| Feature | Reading |
| --- | --- |
| `x`, `y`, `z` | Full span along that world axis. Boxes, ellipsoids and axial lengths of axis-aligned lathes use the native dimensions. Other spans use referenced mesh vertices at float32 precision. |
| `shaft` | Largest outside diameter over a native lathe profile |
| `bore` | Smallest inside diameter of a closed annular lathe |
| `faceted_bore` | Diameter available to a centred round pin in a tessellated bore, calculated as `bore × cos(π / segments)` |

Use `tolerance_mm` for a symmetric range, or nonnegative `minus_mm` and `plus_mm` for separate deviations. Each omitted deviation is zero. The lower size must stay positive. A plan accepts 1–512 named dimensions, up to 512 total checks and up to 512 adjustments. Omit checks for a measurement sheet only.

## Specify fits and stacks

Clearance is **diametral**. The minimum equals the smallest hole minus the largest shaft. The maximum uses the largest hole minus the smallest shaft. Optional `min_clearance_mm` and `max_clearance_mm` are inclusive signed limits. For a press fit, enter negative clearance limits.

* `clearance`, `sliding` and `fastener` require strictly positive clearance throughout.
* `press` and `interference` require strictly negative clearance throughout.
* `transition` requires a range containing both positive and negative clearance.

A range that only touches zero is reported as `possible_contact` and fails those checks. Comparisons allow 10⁻⁹ mm for round-off.

A `fastener` check can replace `shaft` with `"fastener":"M3"`. Supported sizes are M2, M2.5, M3, M4, M5, M6, M8, M10 and M12. The built-in values use the basic major diameter with zero deviation and report an advisory medium clearance `suggested_drill_mm`. Supply a measured shaft dimension to account for actual fastener tolerances.

```json
{
  "name": "Exposed pin",
  "add": ["pin_length"],
  "subtract": ["sleeve_height", "shim"],
  "min_mm": 5.7,
  "max_mm": 6.3
}
```

Place this check in `stacks`. Give at least one `add` term and at least one inclusive limit. To find the minimum, Feta adds all lower sizes and subtracts all upper sizes. It reverses the choices for the maximum. Repeating a name models independent copies of the same part, up to 512 terms per stack. Fit and stack names must be unique.

## Adjust the editable copy

An optional `adjustments` array takes one entry per affected part. The sample uses `{"part":"Sleeve","bore_allowance_mm":0.1,"shrink_percent":1}`.

1. Apply signed `bore_allowance_mm` and `shaft_allowance_mm` changes to the inner and outer **diameters**. Positive values increase size. Edits require a simple four-station rectangular lathe profile, either a straight sleeve or a solid pin. Bore edits require a sleeve. A collapsed wall or closed bore is rejected.
2. Compensate for uniform shrinkage by scaling the whole part by `1 / (1 − shrink_percent / 100)`. Use a percentage from 0 inclusive to 100 exclusive. The pivot is the box or ellipsoid centre, lathe origin, or mesh bounds centre for other shapes.
3. Validate and remeasure the edited geometry. The report separates `source_mm`, compensated `geometry_mm`, and expected post-shrink `nominal_mm`. Tolerances apply to that final nominal size.

For the sample sleeve, the original bore is 8.15 mm. Its compensated diameter is (8.15 + 0.10) / 0.99 ≈ 8.33333 mm. The predicted bore after shrinkage is 8.25 mm, with 8.24558 mm available between the 96 facets.

These are independent worst-case size checks. Choose deviations and shrinkage from measurements of your material and process. Check alignment, regional features on stepped parts, surface finish, press forces and thread engagement separately.
