# Move a tool through 3D targets

Pick a point on a part, give it a list of timed world positions and choose which joints Feta can move. The inverse kinematics solver works out hinge angles and slider distances. The result is an ordinary [motion plan](motion.md) that you can edit, check, export or film.

![The Seed view shows the original arm missing waypoint five by 270.95 mm](images/gallery/reach-ik.png)

## Give the crate a level pass

The [Reach 04 arm](../examples/motion/reach.json) normally carries its crate in a high arc. The [inspection request](../examples/motion/reach-ik.json) asks for a 330 mm horizontal pass with the crate centre 250 mm above the floor. Feta can turn the base, raise the arm and extend the slide. A driven wrist cancels the arm's tilt.

From the repository root with a release build and fresh output paths, run

```sh
F=target/release/feta
mkdir -p out
$F solve-motion examples/motion/reach.json examples/motion/reach-ik.json --review -o out/reach
$F animate examples/motion/reach.json out/reach/motion.json -o out/replay
```

Open `out/reach/review.html` offline in a WebGL 2 browser. Select **Seed** for the original motion. Jump to waypoint 4, then switch to **Solved** without moving the playhead. Follow the crate through waypoint 5. The table shows the requested and actual coordinates in millimetres. Use **Peak key error** to visit the largest miss. The markers remain visible through solid geometry.

## Put an inspection head in the way

The [agent example](../examples/agents/inspection.py) adds a fixed gauge to the same cell. It detects a clearance violation in the original motion, calls `solve_motion` with `refine:true` and runs the returned plan through `simulate_motion`. It checks a 20 mm gap between the gauge and moving assembly as well as the original 8 mm crate-to-platform requirement.

```sh
python3 -B examples/agents/inspection.py "$F" -o out/cell
$F solve-motion out/cell/scene.json out/cell/request.json --review -o out/solved
$F review-motion out/cell/scene.json out/cell/seed.json \
  --compare out/solved/motion.json --substeps 4 -o out/compare
```

Use `out/solved/review.html` to inspect the new path. In `out/compare/review.html`, select the gauge check (check 6), then **Alternative** and **Closest** to locate the smallest sampled gap. Read the [clearance review guide](motion-review.md) for details about the probes and witness points.

The original ram touches the gauge hood. Across 1,321 sampled poses the solved wrist stays at least 44.99 mm from the gauge sensor, the closest pair. Refinement takes the clip from 145 to 331 keys per control. In a separate playback check at 9,217 equally spaced times across the six-second GLB, the largest measured position error fell from 0.703 mm to 0.0996 mm against a 0.1 mm tolerance.

## Specify a request

```sh
feta solve-motion SOURCE.json|MODEL.glb REQUEST.json [--review] -o NEW_DIR
```

Use a native scene, semantic snapshot or static GLB. For an imported model, use the flattened node names from Feta. All XYZ coordinates are in the rest model's world axes with Y up. The embedded plan and target positions use metres even if the scene uses millimetres.

| Field | Meaning |
| --- | --- |
| `plan` | A literal hinge and slider [plan](motion.md#define-a-joint) with valid seed poses. Resolve parameters and geometry edits first. Keep any motion checks here. |
| `part` | Exact name of a part assigned to a joint. |
| `point` | Rest-world XYZ coordinates of the tracked point. It can be a tool tip, a centre or a point offset from the mesh. |
| `controls` | One to 16 distinct keyed joint IDs with explicit `limits`. Each must move the selected part through its parent chain or a drive. |
| `targets` | Two to 1,024 increasing `[seconds, x, y, z]` rows. Begin at zero and end at the plan duration. Repeat a position at a later time to request a hold. |
| `ease` | Default `linear` or `smooth` for cubic easing into and out of each target. |
| `tolerance` | Maximum sampled position error in metres. Defaults to 0.001 (1 mm). |
| `refine` | Optional boolean, default false. Check interpolated playback and insert extra keys where needed. |

Give a control a single `[0, value]` key if you only need a starting guess. The solver starts from the controls at time zero, then uses each solution to seed the next pose. It replaces control keys with linear keys. Other joints keep their existing programs. A dependent joint's `drive` and limits still apply, including when its driver is on a different branch.

## Read the result

- `report.json` records solved samples, world targets, actual points, control values, errors in metres and iteration counts. `maxError` covers the solved keys. With refinement, check the last `playback` entry for the peak across additional samples. A failed solve returns a nonzero exit status with a diagnostic report and no clip.
- `checks.json` reports the separate native motion checks. A failure here also withholds the animation. Include explicit clearance checks for important pairs. The solver follows the supplied path and cannot plan around obstacles.
- `motion.json` contains the solved plan. Replay it against the original model. `model.glb` is the checked animation. Add `--review` for the self-contained comparison. Use the [motion editor](motion-editor.md) for manual changes and repeat the checks after editing.
- Agents can send the same request fields directly to `solve_motion` with optional `groups` and `ifRevision`. The session stays unchanged. Inspect `report.pass` and `motion`, which is null on a miss. Run `simulate_motion` or `animate` with the returned motion as `plan` at the same revision to evaluate the preserved checks.

## Accuracy and limits

Feta solves position only. For orientation, add a drive such as the counter-rotating wrist in the example. The solver uses a [damped least-squares update](https://mathweb.ucsd.edu/~sbuss/ResearchWeb/ikmethods/iksurvey.pdf), includes the contributions of coupled joints and reduces steps that increase the error. It respects [joint limits](https://github.com/moveit/moveit2/blob/2.15.3/moveit_kinematics/kdl_kinematics_plugin/src/kdl_kinematics_plugin.cpp#L435-L521). A local search can miss a reachable pose. Try a different seed, intermediate positions or more frames before changing physical limits.

The base timeline includes video frames, target times and joint keys. A point on a rotating link can leave the requested line between keys. With refinement Feta [checks between solved poses](https://github.com/moveit/moveit2/blob/2.15.3/moveit_core/robot_state/src/cartesian_interpolator.cpp#L219-L271) at one quarter, half and three quarters of each interval. It bisects failing intervals and solves again for up to six rounds. These checks sample the interpolated rig. File precision, untested times and real mechanisms can introduce additional error.

A solve supports up to 4,096 keys per control and 40,000 control keys total. The underlying motion limits also apply, including 16,000 playback samples and 200,000 joint samples per check. Shorten the clip or reduce the frame rate if the budget is exceeded. Verify speed, loads and machine safety separately.
