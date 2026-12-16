# Engineering loop

Give Feta a [parametric CAD design](parametric-cad.md), a list of dimensions it may change and a set of fixed acceptance tests. The local `engineer` command measures the original, tests bounded repairs and stops at the first passing design. It runs deterministically without an AI service. It needs the [Open CASCADE environment](cad.md#install-the-optional-cad-kernel) for precision geometry.

## Repair a linear slide

The [carriage sketch](../examples/cad/solved-slide.json) has four corners and a bore centre. Eight constraints determine its ten coordinates. The [engineering plan](../examples/cad/slide-repair.json) allows only the stop location to change. It requires 56 mm of travel, a return to the original pose and at least 2 mm between the moving carriage and the fixed stop.

![Repaired slide at maximum travel with a 3 mm gap between the carriage and stop](images/engineering-slide.png)

The illustration shows the pose at one second. The blue carriage and gold stop use contrasting colours for identification. The exported CAD model uses the default finish.

From the repository root, build with `cargo build --release --locked`. Use a new output directory.

```sh
F=target/release/feta
mkdir -p out
$F cad solve examples/cad/solved-slide.json
$F engineer examples/cad/solved-slide.json examples/cad/slide-repair.json -o out/slide
$F pose out/slide/motion.glb --time 1 -o out/extended.glb
$F render out/extended.glb --studio --view top -o out/extended.png
```

The carriage starts at X = −30 mm. At full extension its front face reaches X = 41 mm. The stop is 6 mm thick. Moving its centre from X = 45 to 47 mm shifts the near face from 42 to 44 mm.

| Attempt | Stop centre | Closest measured gap | Travel | Result |
| --- | ---: | ---: | ---: | --- |
| Original | 45 mm | 1 mm | 56 mm | Failed clearance |
| First repair | 47 mm | 3 mm | 56 mm | Passed all four checks |

The table rounds distances to the nearest millimetre. Inspect `report.json` for the measured values, witness points and sample times. Motion coordinates use metres. CAD dimensions use millimetres.

## Choose what can change

A simple plan can focus on one manufacturing problem. Save these two files as `shim.json` and `goals.json`. Run `feta engineer shim.json goals.json -o shim-result`.

```json
{
  "version": 1,
  "name": "Shim",
  "units": "mm",
  "parameters": {"thickness":1},
  "features": [{"id":"shim","op":"box","size_mm":[12,"$thickness",10]}]
}
```

```json
{
  "max_attempts": 3,
  "variables": {"thickness":{"min":1,"max":3,"step":1}},
  "checks": [
    {"label":"Mass budget","part":"shim","metric":"mass_g","density_g_cm3":2.7,"max":0.7}
  ],
  "manufacture": {"wall_mm":1.5,"overhang_deg":45}
}
```

At 1 mm the shim fails the wall check. At 2 mm it passes and weighs an estimated 0.648 g. The 3 mm variant would exceed the mass budget. The accepted design retains the named thickness parameter.

- Supply 1–12 `variables`. Each must be a literal numeric input in the CAD design. The starting value must lie between `min` and `max`, inclusive. Use a positive `step` and a maximum of one million intervals per variable. Feta recalculates formulas and [sketch constraints](parametric-cad.md#solve-a-sketch) on every attempt.
- `max_attempts` includes the initial design and defaults to 12. Set it between 1 and 32. Setting it to 1 checks just the original. `tolerance_mm` controls STEP tessellation and defaults to 0.1 mm.
- Include at least one check from the following three groups. All selected checks must pass together.

### Precision measurements

Use up to 128 entries in `checks`. Give each one a unique `label`, an output body ID in `part`, a `metric`, and an inclusive `min`, `max` or both. Bounds must be nonnegative. Measurements use the Open CASCADE solid before tessellation.

| Metric | Quantity |
| --- | --- |
| `span_x_mm`, `span_y_mm`, `span_z_mm` | World-axis dimensions in mm |
| `volume_mm3`, `area_mm2` | Solid volume or surface area |
| `mass_g` | Volume × `density_g_cm3` ÷ 1,000 for a homogeneous solid |
| `solids` | Number of solids in the named output |

The solid count uses exact comparisons. Other measurements allow arithmetic round-off of `1e-9 × max(1, bound)`. Include actual dimensional tolerances in the bounds.

### Manufacturing

Set both `wall_mm` and `overhang_deg` in `manufacture` to run Feta’s [manufacturing checks](manufacturing.md) on every imported part. A thin wall, unverified thickness, overhang or invalid mesh fails the attempt. Adjust the design or print orientation where appropriate. Wall sampling cannot certify a part for production.

### Motion simulation

Embed a [motion plan](motion.md) in `motion` with at least one explicit check. Feta checks joint limits and the sampled motion, including any requested travel, attachment, displacement, clearance and loop tests. Each selected CAD output must transfer as one solid with its original name so that a joint cannot silently move only part of it. Split disjoint bodies into separate outputs. The entire motion plan stays fixed across attempts. Geometry edits, dimensions, constraints and motion repairs are disallowed inside this plan.

These checks sample kinematics. They can miss an event between frames or full containment without surface contact. They do not predict forces, stress or deformation. Add meaningful travel and clearance requirements and increase sampling for faster motion.

## How repairs are selected

1. Resolve the original dimensions and solve the sketches. Build the solid and evaluate all requested checks. A measurement-only rejection can skip tessellation.
2. Rank tested candidates by the fewest failed checks, then by the sum of violation penalties. Invalid geometry ranks behind tested geometry. Measurement penalties use relative error against a fixed bound. Wall and clearance penalties use the measured shortfall. Other failures use a fixed penalty or the measured overhang area scaled to a value between zero and one.
3. Try an unvisited neighbouring setting of the best candidate. The order is deterministic, by parameter name, positive step then negative step. Clip the final step to the bounds. If a step improves the penalty without changing the failure count, use the observed improvement to estimate a larger step towards zero penalty.
4. Rebuild from the original using the proposed values. Every proposed repair must pass the actual checks. The loop stops on success, exhausted settings or the attempt limit. The search is bounded and cannot guarantee that a feasible or optimal design will be found.

## Review or replay a run

`feta cad engineer` is an alias for `feta engineer`. Both refuse an existing destination. On success, open the verified `model.step` or `model.glb`. The folder includes the accepted `design.json`, resolved `history.json`, `scene.json`, `preview.png`, original `source.json`, unchanged `plan.json` and the attempt log in `report.json`. A passing motion plan adds `motion.glb`.

```sh
feta engineer out/slide/source.json out/slide/plan.json -o out/replay
feta cad history out/slide/design.json
```

Each attempt lists the variable settings, the parent attempt, proposal method, failures and check evidence. A failed search returns a nonzero exit code and publishes only `report.json`. Invalid input or a missing CAD installation returns a JSON error. Original files stay untouched.
