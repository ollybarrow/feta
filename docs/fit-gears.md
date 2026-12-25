# Fit spur gears on fixed pins

> Change the gears on these pins for a 1.5 to 1 reduction. Drive from this pin with 24 teeth. Keep the base and both pins fixed. Use a 6 mm face, 0.2 mm radial bore clearance and 0.2 mm circular backlash.

The agent resolves the selected input pin and the second pin on the approved frame. A 24-tooth driver needs 36 driven teeth for this reduction. With 60 mm between axes the module is 2 mm. The two pitch diameters change from 40 and 80 mm to 48 and 72 mm without moving the pins.

## Agent workflow

Discover `gear pair` over [MCP](agent-interfaces.md#mcp) and inspect `scene_fit_gears`. The standalone tool proposes a scene without editing the session. For the change above, pass the following [recipe](model-recipes.md) as the arguments of a single `model_recipe` step inside a `transaction`. Bind `ifRevision` on the transaction to the reviewed selection and check the source digest. Preview with `dryRun:true`. Expect only the two gears in `changedParts`.

```json
{
  "lockParts": ["Base", "Input pin", "Output pin"],
  "steps": [{
    "op": "scene_fit_gears",
    "args": {
      "parts": ["Input pin", "Output pin"],
      "names": ["Driver", "Follower"],
      "driverTeeth": 24, "drivenTeeth": 36,
      "faceWidthMm": 6, "boreClearanceMm": 0.2, "backlashMm": 0.2,
      "replace": true
    }
  }]
}
```

- Use two parallel, solid circular [profile extrusions](profile-extrusion.md) for the pins, in driver then driven order. Their axial spans must overlap by at least the face width. Either extrusion direction works. Feta centres both gears in the overlap.
- Omit `args.replace` for the first fit. Both names must be new. Set it to true only for two approved replacement targets. Both must exist. This replaces their entire shapes, retaining names, order and finishes. Lock everything else. Keep the recipe and pin definitions to revise the pair.
- Each gear takes 18–64 teeth. The module is twice the axis spacing divided by the sum of the counts. A tooth faces the opposite space even with odd counts or diagonal centres. The profile uses a 20° pressure angle, ten straight segments per involute flank and unfilleted roots. A vertex on each flank fixes the specified thickness at the pitch circle. The bore must clear the roots.
- `boreClearanceMm` is a radial minimum of 0.01–5 mm. Feta adds 0.01 mm to the design radius for discretization. At rest each measured pin gap must be between the requested minimum and 0.05 mm above it.
- `backlashMm` is the **total circular backlash at pitch**, 0.05–2 mm and at most half the module. Feta reduces each wheel’s tooth thickness by half that amount and splits the reduction equally between flanks. The closest surface distance is a different measurement.

After acceptance, commit against the same revision. Inspect `recipes[0].steps[0].gears`. The `wheels` array gives each bore, pitch and outside diameter and the measured pin gaps. `nativeGapMm` and `packedGapMm` are minimum tooth gaps over 17 positions including both endpoints of one pitch. Both must reach at least one quarter of the requested backlash. Export the editable scene and GLB from the committed revision. Recheck the returned `motion` plan on the complete GLB with [motion review](motion-review.md), especially after any later edits.

The motion plan prescribes a centred, unloaded rotation. Its signed output/input speed ratio is minus the driver count divided by the driven count. The checks sample a single tooth interval. They do not certify continuous clearance, pin clearance at every angle, contact under torque, strength, manufacturing tolerances or clearance to the rest of the frame. Check other neighbours separately. A fitted module can be nonstandard.

## Reproduce the comparison

[Claude 3D Builds](https://claude.com/resources/articles/claude-3d-builds) showed a push toy with geared legs and wings on 21 December 2026. Its [demonstration](https://assets.claude.com/1c470a6abee452f8d39790ae297e46a03d5d1f11.mp4) gives no measured gear clearances. This benchmark isolates the transmission on an original frame and changes its ratio. The control is Feta [4836c8e](https://github.com/ollybarrow/feta/commit/4836c8ee2c19e0b168ff511fd81b4ab03e8e2439).

The [headless client](../examples/agents/fit_gears.py) replays [three agent decisions](../examples/agents/gear_cases.py) with a simulated pick, a plain-language request, source digest and revision. A connected agent interprets free text. Developers can run the control on the baseline or current binary and the fitted case on the current binary, using fresh directories.

```sh
python3 -B examples/agents/fit_gears.py feta --control -o out/stock
python3 -B examples/agents/fit_gears.py feta -o out/fitted
```

The control uses `mech_spur_pair`, two `profile_involute_gear` sketches and a transaction with two `extrude_profile` steps. The client rotates both profiles to the correct phase and supplies the same bore allowance. The stock sketch has no backlash setting. The new step derives both profiles and the motion plan from the selected pins and dimensions.

### Measured results

Each case samples the actual teeth on the reopened Packed GLB. With 0.2 mm circular backlash the target is at least 0.05 mm between surfaces at every sampled position.

| Assembly | Control minimum | Fitted minimum | Passing positions, control → fitted | Compact recipe bytes, control → fitted |
| --- | ---: | ---: | ---: | ---: |
| Toy, 20 driving 40 | 0.0032 mm | 0.0940 mm | 0 → 17 of 17 | 34,157 → 261 |
| Revised toy, 24 driving 36 | 0.0078 mm | 0.0941 mm | 0 → 17 of 17 | 34,149 → 260 |
| Winch, 20 driving 30 on a 30 × 40 mm offset | 0.0014 mm | 0.0945 mm | 0 → 17 of 17 | 28,751 → 261 |

For each case the client made 19 → 16 MCP calls after loading, including discovery, dry run, commit, exports and verification. Both runs also used one CLI motion review per case. Across all three cases this gives 59 → 50 MCP calls including the two seed loads. The byte counts cover compact recipe arguments only. The new tool does additional native mesh checks. Call savings do not imply lower elapsed time.

To check the actual backlash, intersect each exported tooth flank with its pitch circle. For module 2 mm, nominal tooth thickness at pitch is π mm. Subtract each gear’s measured arc thickness from π mm and add the two reductions. The control gave 0.032–0.045 mm across the three layouts. The fitted pairs were within 0.00002 mm of the 0.2 mm request. This measures exported coordinates only. The [regression test](../tests/modelling_tools/gears/measure.rs) checks the pitch vertices on another pair before and after revision.

Both paths kept the base and pin definitions and GLB bounds unchanged. All six delivered bore gaps were 0.2064 mm to four decimal places. All 340 independent tip and root probes across the three models were within 0.01 mm. Inspect each case’s `report.json` for the actual calls and `review/report.json` for per-pose distances.

Engineering references include [KHK standard spur dimensions](https://khkgears.net/new/gear_knowledge/gear_technical_reference/calculation_gear_dimensions.html), [BOSL2 circular backlash](https://github.com/BelfrySCAD/BOSL2/blob/master/gears.scad) and the phase connections in [Coros et al., 2013](https://crl.ethz.ch/papers/CDMC_final.pdf).
