# Drive a rocker from a gear

> Fit a rocker that swings 45 degrees for every two turns of this 20-tooth driver. Keep the frame and all three pins fixed.

An external gear pair turns the second wheel once in the opposite direction. An off-centre stud on that wheel pushes a rod, which rocks an arm about the third pin. The distance from the second axle to the stud sets the swing. One wheel serves as both gear and crank, so the two solids never compete for the same space.

See [Pippin](push-toy.md) for a complete push toy that uses this arm to drive four legs and two wings.

## Fit and revise

1. Bind the selected driver pin to the [reviewed scene and revision](guarded-edits.md). Resolve the other two pins by name. Discover `geared rocker` over [MCP](agent-interfaces.md#mcp), then request the schema of `scene_fit_geared_rocker`. Its example includes a complete three-pin frame. The standalone operation returns a proposed scene and leaves the session untouched.
2. Put the operation in a [recipe](model-recipes.md). The example below fits a frame with 45 mm between gear axes and 80 mm from the second axle to the rocker pivot. Preview the recipe in a transaction with `dryRun:true` and the request's `ifRevision`. Confirm the six changed names before committing against the same revision.

```json
{
  "lockParts": ["Base", "Input pin", "Middle pin", "Output pin"],
  "steps": [{
    "op": "scene_fit_geared_rocker",
    "args": {
      "parts": ["Input pin", "Middle pin", "Output pin"],
      "names": ["Driver", "Follower", "Rocker", "Rod", "Crank stud", "Rocker stud"],
      "driverTeeth": 20, "drivenTeeth": 40, "swingDeg": 45,
      "rockerMm": 40, "couplerMm": 80, "widthMm": 10, "thicknessMm": 4,
      "studRadiusMm": 2, "boreClearanceMm": 0.2, "axialGapMm": 0.5, "backlashMm": 0.2
    }
  }]
}
```

3. Inspect `recipes[0].steps[0].gearedRocker`. Compare `crankMm`, `eccentricWebMm`, `bores` and `gears` with the drawing. Export the editable scene and static GLB. Pass `motion` from that same report as `plan` to [simulate_motion](motion.md) with the committed revision and `includeModel:true`. Check the loop, rocker travel and rod attachment. Reopen the animated GLB with `pose` at both reversals and inspect the stud and gear together.
4. For “Increase this rocker’s swing to 60 degrees. Keep the drive ratio, driver, base and pins fixed,” bind the new pick and revision. Add `Driver` to the locks, set `args.replace` to true and `swingDeg` to 60. Refit from the saved dimensions. Replacement preserves names, order and finishes. Only the follower, rocker, rod and two studs should change. Save the new plan with the new GLB.

## What the fit checks

- Use three parallel solid circular profile extrusions on XY, XZ or YZ. The common shaft span must fit the gears and rocker in one layer. The rod clears the highest pin end by `axialGapMm` on the positive coordinate side. All six moving parts remain editable profile extrusions.
- The [spur pair](fit-gears.md) sets tooth phase, module and backlash. The driven count must be a whole multiple of the driver count, each between 18 and 64, so every named part returns to its initial pose after one crank turn. Feta samples tooth gaps at 17 positions over one pitch on the native and Packed gears.
- The [four-bar solver](fit-linkage.md) sets the crank radius and reversal times. The stud starts on the line from the second axle towards the third, independently of tooth indexing. Feta reserves at least 1 mm between the stud hole and both the shaft hole and the inscribed tooth-root boundary. It measures the mating bore gaps at rest on native and reopened Packed geometry.
- The rocker must clear both gears through its conservative circular sweep. Feta also rejects fixed parts whose bounding boxes enter the space reserved for gears, arm, studs or rod. These boxes can reject a close-fitting enclosure even when its cavity would clear the moving parts.
- This is prescribed motion. The crank advances one turn in two seconds and the input turns backwards by `inputTurns`. The model omits stud retention, friction, loads and torque. Measured digital clearances do not establish physical print tolerances or durability.

## Reproduce the comparison

The December 21, 2026 [Claude 3D Builds demonstration](https://claude.com/resources/articles/claude-3d-builds) shows a geared push toy moving its legs and wings. This original test isolates one driven output. [Coros et al.](https://la.disneyresearch.com/publication/computational-design-of-mechanical-characters/) describe coupled gear and pin constraints. The [BOSL2 eccentric cam example](https://github.com/BelfrySCAD/BOSL2/blob/bf990e7fec3ab2bc402f7766bffdf81d1ad9b79f/gears.scad#L8268-L8296) illustrates independent installation and drive angles.

The [headless client](../examples/agents/fit_geared_rocker.py) replays fixed agent decisions for the [requests and drawings](../examples/agents/geared_rocker_cases.py). A connected agent interprets new wording. Run with two fresh output directories.

```sh
python3 -B examples/agents/fit_geared_rocker.py target/debug/feta --control -o out/separate
python3 -B examples/agents/fit_geared_rocker.py target/debug/feta -o out/coupled
```

The control on Feta `fb98122` combines `scene_fit_gears` and `scene_fit_linkage` on the same middle pin. The client synchronizes their motion. The animation reaches the requested swing even though the crank occupies the driven gear and the stud intersects solid material. The integrated recipe replaces those two steps with one. The comparison measures geometry on Feta. Claude published no equivalent clearance measurements.

### Measurements on reopened exports

| Request | Input turns | Crank radius | Failed surface samples, separate → integrated | Integrated stud gap | Peak rod misalignment |
| --- | ---: | ---: | ---: | ---: | ---: |
| Toy, 45° | 2 | 14.886 mm | 48 → 0 of 840 | 0.20654 mm | 0.00183 mm |
| Revised toy, 60° | 2 | 19.510 mm | 48 → 0 of 840 | 0.20654 mm | 0.00267 mm |
| Inclined pump, 45° | 3 | 14.141 mm | 48 → 0 of 912 | 0.20654 mm | 0.00173 mm |

Each comparison uses the same request, selection and original frame. The revision starts from each method's first result. The pump uses 18 and 54 teeth on pins spaced 36 mm apart with the rocker pivot 76 mm from the crank on an inclined baseline.

All 48 misses per control were at the missing eccentric bore, sampled at rest and at both reversals. Peak surface error fell from 2 mm to under 0.008 mm against a 0.05 mm tolerance. The control stud touched solid gear material. The integrated samples cleared the 0.2 mm radial minimum. Each plan also passed a separate 963-pose linkage check. The table rounds the peak misalignment up. The revision held the driver, base and all three pins fixed with zero measured drift.

Each run took 23 → 21 MCP calls after loading, including discovery, preview, commit, export and verification. The control includes an extra schema lookup and one diagnostic measurement between the wheel and separate crank. Both methods use one transaction for the commit.
