# Hang a panel on fixed screws

> Hang this back on the two wall screws with a 14 mm drop. Allow 0.2 mm clearance and 1.5 mm head overlap. Keep everything else fixed.

Resolve “this back” from the selected part, revision and scene digest. Search [MCP discovery](agent-toolkit.md) for `hang on screws`. The `scene_fit_keyholes` schema includes a runnable two-screw scene. The tool reads the head, shank, mounting face and seated position from the assembly. It returns an editable proposal and a motion plan. The session stays unchanged.

## Plan and revise

On the schema example's loaded scene, the first [recipe](model-recipes.md) is

```json
{
  "lockParts": ["Left", "Right"],
  "steps": [{
    "op": "scene_fit_keyholes",
    "args": {
      "parts": ["Back"],
      "fromParts": ["Left", "Right"],
      "dropMm": 14,
      "clearanceMm": 0.2,
      "minOverlapMm": 1.5
    }
  }]
}
```

For an enclosure, add the exact names of its other moving parts to `args.carry`. Lock them and every other approved part in `lockParts`. Locks protect the design while the animation moves the enclosure as a unit. Preview the recipe in a [transaction](guarded-edits.md) with `dryRun:true`. Confirm only the panel changes. Commit with the same `ifRevision` and require `committed:true`.

> Change the drop on this back to 20 mm. Keep everything else fixed.

Refresh the selection and revision. Set `dropMm` to 20 and add `"previous":{"dropMm":14,"clearanceMm":0.2}` to the step arguments. Feta matches the old polygons point by point on the same screws. If the cuts were changed or the screws moved, refit from the uncut panel in a fresh proposal. Unrelated bores stay in the profile.

Read `recipes[0].steps[0].keyholes` from the transaction. Inspect each slot's `native` and `packed` results. Pass `keyholes.motion` as the plan to `simulate_motion` on the committed revision. It slides the raised assembly over the heads for one second and lowers it for one second. Reopen both the export and the animated GLB at entry and at the seat. Check the cut walls, screw positions and locked parts.

## Scope of the fit

- Start with a box or XY or YZ profile extrusion in its final position, Y up. A box becomes a rectangular profile. The head opening lies below the narrower seat. Reported `seatM` and `entryM` are world points in metres at mid-thickness.
- Use 1–16 fixed screws with a common axis along positive or negative X or Z. Each is an open-profile lathe with at least 32 segments. Its six stations run from head to tip, starting and ending on the axis. Use two equal head radii then two equal shank radii, with a square shoulder. See the discovery example. Sizes and positions can differ.
- The drop must be at least the largest head diameter plus twice the clearance plus 0.1 mm. Clearance ranges from 0.01 to 5 mm. For each screw Feta measures radial growth after packing and adds 0.0055 mm for chords and rounding. It applies at least 0.01 mm in total and reports this extra radius as `allowanceMm`. On native and reopened Packed meshes Feta checks the closest radial gap at head entry and along the entire shank stroke. Each must reach the requested clearance with at most 0.05 mm extra. The axial space under the head must also meet the minimum.
- Overlap measures continuous panel material covered on **each side** at the horizontal centreline of the seated head. Feta uses the inscribed head radius. The report gives the smaller overlap.
- Up to 63 carried parts are checked against the screws. A conservative projection of triangles in the head's path can reject sloping shapes that would clear. Other obstacles, wall anchorage, gravity, deflection and load capacity are outside this check. Test real hardware and material before use. The example clearance is a design target. [Prusa's guidance](https://help.prusa3d.com/article/modeling-with-3d-printing-in-mind_164135) suggests starting at 0.3 mm for moving printed parts and adjusting to the process.

## Reproduce the comparison

The December 21, 2026 [Claude 3D Builds example](https://claude.com/resources/articles/claude-3d-builds) shows a wall-mounted LED enclosure, a pull-apart view and a stress estimate. It gives no screw-fit measurements. This original assembly adds fixed hardware and a specified mounting stroke.

The [headless MCP client](../examples/agents/fit_keyholes.py) replays agent decisions for three known requests. It binds the selected surface, part, scene digest and revision without calling a language model. Run it with a control binary from `5beb8fb` and a new binary, using fresh directories.

```sh
python3 -B examples/agents/fit_keyholes.py /path/to/previous/feta --control -o out/control
python3 -B examples/agents/fit_keyholes.py target/release/feta -o out/mounts
```

The control calls `profile_keyhole` once per size, transforms the points, reconstructs the panel and its bores with `extrude_profile` and supplies a separate motion plan. A diagnostic with nominal radii falls short of the 0.20 mm target. The passing control adds 0.01 mm per radius. Feta's fitted recipe reads the hardware and keeps the existing panel definition.

| Case | Nominal minimum | Corrected control and fit | Client vertices | Recipe bytes | MCP calls |
| --- | ---: | ---: | ---: | ---: | ---: |
| LED display, 14 mm | 0.19278 mm | 0.20273 mm | 198 → 0 | 8,273 → 476 | 26 → 25 |
| Selected revision, 20 mm | 0.19278 mm | 0.20273 mm | 198 → 0 | 8,293 → 519 | 26 → 25 |
| Key rack, 16 mm, unequal screws | 0.19218 mm | 0.20217 mm | 195 → 0 | 7,746 → 274 | 27 → 25 |

Minimum gaps come from 17 motion samples. The fitted tool also checks the complete projected stroke. Counts include discovery, preview, commit, export and verification after load, excluding the separate nominal diagnostic. Bytes count the compact recipe including locks. Both passing approaches use one recipe step. The main saving is the amount of geometry the agent has to supply.

Across the three cases the client checked 3,712 surface points on the reopened static and animated GLBs. The largest error was below 0.0101 mm. All 18 other parts of each display and all six other parts of the rack kept their definitions and exported bounds. These figures compare Feta implementations on these inputs only.
