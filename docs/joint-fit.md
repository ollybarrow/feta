# Fit several dimensions to one survey

“Fit this window to the measured display edges. Keep the mounting holes and all other parts fixed.”

A person can point at the bezel in [Build station](disassembly.md#present-and-edit-a-model) and describe the change. The agent needs the matching source, a recipe and registered XYZ measurements. It decides which dimensions may change. Feta can solve for two to four together, keep approved parts locked and check the result against measurements withheld from the fit.

## Try a coupled fit

Search for “fit dimensions from surface measurements” with [MCP discovery](agent-interfaces.md#mcp) and inspect `model_recipe`. In a fresh session, use these arguments for a read-only proposal. The left and right sides of the slot both depend on the width and the horizontal offset.

```json
{
  "parameters": {"width": 22, "offset": 0},
  "steps": [{
    "op": "extrude_profile",
    "args": {
      "name": "Cover",
      "profile": {"type": "rectangle", "size_mm": [56, 38]},
      "distance_mm": 10,
      "holes": [{
        "type": "rectangle", "size_mm": ["$width", 14],
        "center_mm": ["$offset", 0]
      }]
    }
  }],
  "fit": {
    "parameters": [
      {"parameter": "width", "min": 16, "max": 26},
      {"parameter": "offset", "min": -2, "max": 2}
    ],
    "targets": [{"name": "Cover", "unit": "mm", "tolerance": 0.05,
                 "points": [[-11.5, -2, 5], [-11.5, 0, 5], [13, 3, 5]]}],
    "verify": [{"name": "Cover", "unit": "mm", "tolerance": 0.05,
                "points": [[-11.5, 3, 7], [13, -3, 3]]}]
  }
}
```

Expect `fit.values.width` near 24.5 and `fit.values.offset` near 0.75, both in mm. Inspect `fit.initial`, `initialRmsMm`, `rmsMm`, `evaluations`, `targets` and `verify`. To see a rejection, change the last verification point’s X to 11. The fitted dimensions stay the same. The proposal has no scene and a transaction cannot commit it.

For an existing model, keep its revision, use `replace: true` on the affected [generators](assembly-recipes.md) and put all approved names in `lockParts`. Use the fitted recipe as the only [transaction](guarded-edits.md) step. Preview with `dryRun: true` and submit with the same `ifRevision` after review. Require `committed: true` and check `changedParts`. Archive the original survey and scene. To rebuild from that scene without searching again, merge the returned `recipes[0].fit.values` into the [recipe overrides](model-recipes.md) and remove `fit`. Repeat the [surface checks](surface-checks.md) on the exported file.

## Choose a well-constrained fit

- Name distinct literal numeric inputs. Use finite increasing bounds that contain each initial value, including overrides. Each interval uses the parameter’s own units. Derived expressions update at every build. For a [single input](recipe-calibration.md), keep using `parameter`, `min` and `max` directly on `fit`.
- Start near the intended shape. Include measurements on opposite faces or at several sections. A sparse or symmetric survey may not identify a unique solution. A point nearest a flat cap instead of the intended wall can give no useful direction for correcting the wall.
- The solver compares reference points to the closest triangles on each named part. It estimates how those displacement vectors change by perturbing each input by 0.1% of its interval. It then tries damped least-squares steps, fixing dimensions at their bounds as necessary. The best sampled native point RMS wins. The shared `maxEvaluations` budget is 6–32 builds, default 20, including the initial model and derivative samples. A trial that fails to build aborts the operation.
- This is a local search. Holdouts and final guards can veto the winner but cannot steer it. Every target and holdout must pass on both the native and decoded Packed surfaces. This checks sampled locations only. Verify clearance, unobserved features and assembly behaviour separately.

The [Ceres Solver guide to nonlinear least squares](https://ceres-solver.readthedocs.io/latest/nnls_solving.html) and [numerical derivatives](https://ceres-solver.readthedocs.io/latest/numerical_derivatives.html) describe the underlying techniques. Feta reuses its own triangle queries and linear solver.

## Reproduce the comparison

Anthropic’s [21 December 2026 LED enclosure demo](https://claude.com/resources/articles/claude-3d-builds) shows the assembly, exploded view and a stress estimate. The [Change workflow](https://support.claude.com/en/articles/19151300-get-started-with-claude-3d-builds) accepts a selection and a description. We added a dimensional challenge on an original model. The comparison uses Feta [4a6f42b](https://github.com/ollybarrow/feta/commit/4a6f42b23d1c9fabd7d196ce0edb45dbbb6312e2) as the control. We did not run Claude.

The [headless MCP example](../examples/agents/joint_fit.py) runs two synthetic briefs. In a live workflow the connected agent interprets the request and supplies a recipe and survey. This example supplies those decisions for the two fixtures. It can also bind a fresh saved selection on the exact display seed using `--display-pick FILE` with the opening request above. The offline viewer alone cannot interpret arbitrary instructions.

- The [display](../examples/agents/window_survey.py) starts with a centred 136 × 42 mm opening in a 160 × 82 mm bezel. Fit width, height and two centre offsets from 12 wall points. Check 864 separate points on the window, outer rim and four mounting holes at three depths. A different agent could also derive the dimensions directly from this rectangular survey.
- The [Caldera intake](../examples/agents/intake_twist.py) uses calibrated front and top landmarks on a 5 × 5 grid per vane. Fit centre depth and its variation across the span using 72 points on eight curved vanes. Keep 2,584 analytic samples and a [three-quarter camera view](../examples/agents/intake_views.py) out of the fit. The camera score measures the visible right intake against an independently constructed dense reference.

Run these developer checks from the repository root with Python 3.10 or newer and Pillow. For the original control, point both commands that use `--control` at a binary built from the linked commit. The same scalar mode also runs on current Feta.

```sh
cargo build --locked
feta="$PWD/target/debug/feta"
python3 -B examples/agents/joint_fit.py "$feta" --control -o sequential
python3 -B examples/agents/joint_fit.py "$feta" -o joint
python3 -B examples/agents/joint_fit.py "$feta" --case display --offsets-first --control -o position-control
python3 -B examples/agents/joint_fit.py "$feta" --case display --offsets-first -o position-joint
python3 -B examples/agents/intake_views.py "$feta" sequential/caldera
python3 -B examples/agents/intake_views.py "$feta" joint/caldera
```

The control performs one sweep in the order listed above. The second display experiment puts the offsets first. Each scalar search sees all fitting points and carries its best value forward. Only the final step can commit. The joint fit gives all dimensions one shared budget. Neither approach uses the holdouts to choose parameters. Compare `report.json` in each case. For passing jobs, open `review.html` or inspect the editable scene, resolved recipe, GLB and independent `delivered.json` checks. A rejected proposal keeps the original session unchanged.

| Job | Candidate builds, sequential → joint | Peak held-out error, sequential → joint | Tolerance |
| --- | ---: | ---: | ---: |
| Display, size first | 80 → 16 | 1.250 → 0.0074 mm | 0.05 mm |
| Display, position first | 80 → 16 | 0.0073 → 0.0074 mm | 0.05 mm |
| Caldera vanes | 40 → 16 | 0.0579 → 0.0580 mm | 0.30 mm |

Order mattered for the sequential fit. Starting with size left the width at its 130 mm lower bound. Feta rejected the candidate after 84 verification points missed tolerance. Starting with position passed all 864 checks in 17 MCP calls. Its peak error was about 0.0001 mm lower than the joint fit’s.

Both joint fits took 14 MCP calls including two lock audits and a check of the reopened GLB. Both produced the same GLB and passed all 864 checks. The fitted window measured 132.6 × 40.6 mm centred at (1.4, −0.4) mm within 0.00001 mm per **recipe input**. The table reports deviations on the exported surfaces.

Both intake fits passed. The joint fit used 13 MCP calls versus 14 for the control. It recovered 7.37057 mm of centre depth and 1.73700 mm of spanwise variation against 7.35 and 1.70 mm respectively. Its worst held-out distance was about 0.0001 mm higher. For both methods the visible right intake’s silhouette overlap (intersection over union) rose from 73.70% on the seed to 99.83%.

Across both joint fits, a separate comparison of decoded GLB positions found no movement in 23,745 vertices on the 107 locked parts. The example checks their scene definitions and exported bounds.

Candidate counts measure rebuilds inside the fits. They exclude initial construction, independent references and file checks. These are synthetic measurements of a local search on these inputs, with no claim about elapsed time or global accuracy.
