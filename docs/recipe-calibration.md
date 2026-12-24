# Recover a missing dimension from measurements

Use `model_recipe.fit` when you know how an assembly is built but one continuous dimension is uncertain. Supply registered XYZ measurements on named surfaces. Feta varies one parameter, rebuilds the dependent parts and returns the best sampled value. You can check a separate set of points before accepting the revision.

When several measurements depend on one another, [fit two to four dimensions together](joint-fit.md). For example, both the width and the centre of a display window affect the measured position of its left edge.

## Fit a cover

Start with an empty session. Ask `discover_tools` for `{"query":"fit recipe parameter to surface samples"}`, then `{"name":"model_recipe"}`. Try these arguments with `model_recipe`. In discovery mode use `call_tool` with `name` set to `model_recipe` and this object as `arguments`.

```json
{
  "parameters": {"depthMm": 8},
  "steps": [{
    "op": "extrude_profile",
    "args": {
      "name": "Cover",
      "profile": {"type":"rectangle", "size_mm":[60,40]},
      "distance_mm": "$depthMm"
    }
  }],
  "fit": {
    "parameter": "depthMm", "min": 3, "max": 19,
    "targets": [
      {"name":"Cover", "unit":"mm", "points":[[0,0,13.75]], "tolerance":0.05}
    ],
    "verify": [
      {"name":"Cover", "unit":"mm", "points":[[10,-10,13.75]], "tolerance":0.05}
    ]
  }
}
```

The initial height misses by 5.75 mm. Inspect `fit.value`, `fit.initialRmsMm`, `fit.rmsMm`, `fit.evaluations` and both surface reports. Only a passing proposal includes the editable scene. Try changing just the verification point's Z to 16 mm. The chosen depth stays the same and the proposal fails.

To apply the recipe in one undoable revision, make it the only step in a [transaction](guarded-edits.md). For an existing model, omit `scene`, set `replace: true` on generators for existing names and list approved names in `lockParts`. Use the revision of that model on the outer call.

```python
request = dict(ifRevision=revision, steps=[dict(op="model_recipe", args=recipe)])
result = call("transaction", request)
report = result["recipes"][0]
if result["committed"]:
    replay = dict(recipe, overrides={**recipe.get("overrides", {}),
                                    report["fit"]["parameter"]: report["fit"]["value"]})
    del replay["fit"]
```

Keep the seed, original measurements and resolved recipe together. The replay uses an ordinary [parameter override](model-recipes.md) from the same seed. Run the checks again after further edits. A failed check or `dryRun: true` leaves the session unchanged.

## Choose measurements that constrain the dimension

- Choose a literal numeric input. The parameter, bounds and returned value all use the recipe's own units. Derived parameters update at each trial. The initial override or default must lie inside the finite, increasing interval.
- `targets` and optional `verify` each use the [surface checks array](surface-checks.md), with up to 32 distinct names and 16,384 points per array. Each group declares its own unit for points and tolerance. These observations are fixed inputs. Keep verification samples separate from the fitting data.
- The objective is the root mean square distance from target points to their named native triangle surfaces, pooled across all points in mm. Dense groups carry more weight. Search compares the initial value and endpoints, then narrows the interval with golden-section search. The `maxEvaluations` budget is 6–32, default 20. A trial that cannot build valid geometry aborts the request.
- Pick bounds with one minimum. Nearest-surface distances can flatten when another face is closer. Try measurements near opposite edges or narrower bounds. Flat objectives retain the initial value on ties. A pass cannot establish uniqueness, signed clearance or accuracy between samples.
- Feta fixes the winner before measuring `verify` or running recipe checks. Every target and verification point must be within tolerance on both native geometry and a freshly decoded Packed GLB. Ordinary recipe and transaction checks can still veto the change. Check the delivered GLB separately if it travels through another exporter.

## Reproduce both assemblies

From the repository root, use Python 3.10 or later. Pillow is needed for the camera score. Use fresh output directories.

```sh
cargo build --locked
feta="$PWD/target/debug/feta"
python3 -B examples/agents/calibrate.py "$feta" -o out/fitted --view
python3 -B examples/agents/intake_views.py "$feta" out/fitted/caldera
python3 -B examples/agents/calibrate.py "$feta" -o out/control --baseline
cmp out/control/caldera/model.glb out/fitted/caldera/model.glb
cmp out/control/display/model.glb out/fitted/display/model.glb
```

The [MCP client](../examples/agents/calibrate.py) starts an isolated session for each assembly. Open each `review.html` in a WebGL browser to [compare the seed and fitted revision](disassembly.md#compare-two-revisions). Select **Duct vane 1 R** or **Bezel**, then **Isolate**. The reported peaks come from verification points.

The [control](../examples/agents/calibration_control.py) uses a disposable session because it commits trials. It runs the same 20 evaluations through individual transaction and surface-check requests, replaying the winner when necessary. Counts include discovery, construction, seed and final exports, lock audits, verification of the delivered files and, for Caldera, an independent reference build. They exclude the optional viewer and camera scoring commands.

## Measured results

These synthetic jobs compare the scripted control on [c2c8556](https://github.com/ollybarrow/feta/commit/c2c8556bf45d9267f24b8ae18584b188174d118c) with the built-in fit. Both used the same measurements and search budget.

| Assembly and parameter | Target points | Reference → fitted (mm) | Held-out points | Peak error / limit (mm) | MCP calls, control → fit |
| --- | ---: | ---: | ---: | ---: | ---: |
| Caldera intake nose | 72 | 7.35 → 7.37073 | 2,584 | 0.06854 / 0.30 | 56 → 15 |
| Display width | 2 | 187.4 → 187.40034 | 386 | 0.00636 / 0.05 | 53 → 13 |

For each job the two workflows produced byte-identical GLBs. The fit committed one revision. All 91 locked Caldera parts, including the lamps and grille, and all four display posts retained their definitions and GLB bounds. The call reduction measures client round trips. Both workflows still built 20 candidates.

The independent three-quarter view scores only the four right intake vanes. In a 640 × 448 render, their mask overlap with the dense analytic reference (intersection over union) rose from 74.09% on the seed to 99.72% on the fitted export. This measures the model revision. The scripted control reached the same geometry. Neither workflow used that view during search.

## Method references

The [SciPy bounded scalar minimizer](https://docs.scipy.org/doc/scipy/reference/generated/scipy.optimize.minimize_scalar.html) documents local one-dimensional minimization. Feta implements a golden-section search with explicit endpoint tests and no SciPy dependency. [CAD-Refiner, CVPR 2026](https://openaccess.thecvf.com/content/CVPR2026/html/Yuan_CAD-Refiner_A_Unified_Framework_for_CAD_Generation_and_Iterative_Editing_CVPR_2026_paper.html) investigates geometric feedback in iterative CAD editing. Here the feedback comes directly from measured surfaces on an existing parametric model.
