# Move a tool through 3D targets

Pick a point on a part, give it a list of timed world positions and optional orientations, then choose which joints Feta can move. The inverse kinematics solver works out hinge angles and slider distances. The result is an ordinary [motion plan](motion.md) that you can edit, check, export or film.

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

## Control orientation

The [Ember 35](../examples/video/camera.json) pivots around the body origin. A turn there would move the front of the lens. The [six-axis request](../examples/motion/ember-pose.json) asks Feta to keep a point on the glass at **(7, −5.5, 47) mm** while the camera pans, tilts and rolls. Three slides compensate for the moving lens. All 87 parts move with the last joint.

![Ember 35 and its target axes in the offline pose review](images/gallery/ember-pose.png)

Run these commands from the repository root with fresh output paths. FFmpeg is needed only for the MP4.

```sh
F=target/release/feta
mkdir -p out
$F solve-motion examples/video/camera.json examples/motion/ember-pose.json --review -o out/lens
$F video out/lens/model.glb --play --storyboard examples/motion/ember-pose-film.json \
  --director out/director.html
$F video out/lens/model.glb --play --storyboard examples/motion/ember-pose-film.json \
  -o out/ember.mp4
```

In `out/lens/review.html`, select waypoint 4 at 4.25 seconds and toggle **Seed** and **Solved**. The seed already holds the lens in the right place. Only the solved version turns the camera to portrait. With **Axes** on, the solid X, Y and Z arrows should line up with the longer dashed target arrows. Orbit to see an axis that points into the screen. Select **Peak key error** under either chart to visit the worst sampled key for that quantity.

Use `out/director.html` to reframe the [four shots](../examples/motion/ember-pose-film.json) and download the changed storyboard. The rig controls the product. The [director](video-director.md) controls the viewer's camera.

The first 145 keys held the point within 0.05 mm, but the rotation missed by up to 0.07457° between keys. Refinement inserted 16 keys per control. Over 641 playback samples the largest errors were 0.03611 mm and 0.04966° (rounded up). An independent check of the exported GLB at 9,217 evenly spaced times also passed both limits.

### Give an agent angles in degrees

The [Python example](../examples/agents/lens.py) sends `load`, `solve_motion` and `animate` to one JSON Lines session. Without `--poses` it solves the same lens lock. Supply the [second take](../examples/motion/ember-traverse.json) to move the lens and reorient the body together.

```sh
python3 -B examples/agents/lens.py "$F" --poses examples/motion/ember-traverse.json -o out/traverse
$F solve-motion examples/video/camera.json out/traverse/request.json --review -o out/review
```

Each row in the helper's input is `[seconds, x_mm, y_mm, z_mm, pan_deg, tilt_deg, roll_deg]`. For example, `[3, 45, 10, 47, -38, -10, 32]` puts the lens 45 mm along X at three seconds. The helper converts millimetres to metres and composes right-handed pan about Y, tilt about the turned X and roll about the resulting Z. These are desired world poses. Feta solves the six joint tracks between them.

### Specify rotations directly

Give one `[x,y,z,w]` quaternion in `orientations` for each row in `targets`, in the same order. The rotation maps the part's rest-world axes to the requested world axes, including any motion of the parent. A zero rotation is `[0,0,0,1]`. A positive 90° turn about Z can be written as `[0,0,1,1]` because Feta normalizes nonzero inputs. Repeat an orientation to hold it while translating. Repeat a position to turn in place.

Between targets Feta uses [spherical interpolation](https://github.com/KhronosGroup/glTF/blob/5fee79829eb718a9a62c5913de82ef0b02f81f05/specification/2.0/Specification.adoc#L3419-L3458) with the same timing as the point. Opposite signs of a quaternion describe the same rotation. The shorter arc wins, so use intermediate targets less than 180° apart to specify a turn direction or a full revolution. Leave enough time for the rig to follow it.

The solver adds angular velocity to the [world-space point Jacobian](https://mujoco.readthedocs.io/en/4.2.0/APIreference/APIfunctions.html#mj-jac) and uses the [short rotation vector](https://github.com/google-deepmind/mujoco/blob/4.2.0/src/engine/engine_util_spatial.c#L115-L129) from actual to target. A pose must pass both tolerances independently. A rig with only sliders can translate but cannot actively turn. For fewer controls, choose compatible goals or omit `orientations` to leave the rotation free.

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
| `orientations` | Optional list of nonzero [rotation quaternions](#specify-rotations-directly), one per target. |
| `angleTolerance` | Maximum sampled rotation error in degrees, greater than 0 and at most 180. Defaults to 0.5. Use only with `orientations`. |
| `ease` | Default `linear` or `smooth` for cubic easing into and out of each target. |
| `tolerance` | Maximum sampled position error in metres. Defaults to 0.001 (1 mm). |
| `refine` | Optional boolean, default false. Check interpolated playback against both active limits and insert extra keys where needed. |

Give a control a single `[0, value]` key if you only need a starting guess. The solver starts from the controls at time zero, then uses each solution to seed the next pose. It replaces control keys with linear keys. Other joints keep their existing programs. A dependent joint's `drive` and limits still apply, including when its driver is on a different branch.

## Read the result

- `report.json` records solved samples, world targets, actual points, control values, errors in metres and iteration counts. `maxError` covers the solved keys. With refinement, check the last `playback` entry for the peak across additional samples. A failed solve returns a nonzero exit status with a diagnostic report and no clip.
- For pose requests each key also has `targetOrientation`, `actualOrientation` and `angleError` in degrees. The report's `maxAngleError` covers keys. Each `playback` entry includes its own `maxAngleError` and `worstAngle`, which can occur at a different time from the largest position error.
- `checks.json` reports the separate native motion checks. A failure here also withholds the animation. Include explicit clearance checks for important pairs. The solver follows the supplied path. When the route can change between stops, give the planner [Cartesian goals](cartesian-goals.md) or [joint poses](joint-paths.md).
- `motion.json` contains the solved plan. Replay it against the original model. `model.glb` is the checked animation. Add `--review` for the self-contained comparison. Use the [motion editor](motion-editor.md) for manual changes and repeat the checks after editing.
- Agents can send the same request fields directly to `solve_motion` with optional `groups` and `ifRevision`. The session stays unchanged. Inspect `report.pass` and `motion`, which is null on a miss. Run `simulate_motion` or `animate` with the returned motion as `plan` at the same revision to evaluate the preserved checks.

## Accuracy and limits

Feta tracks one point and, optionally, the orientation of its part. Keep existing drives for mechanical couplings such as the counter-rotating wrist. The solver uses a [damped least-squares update](https://mathweb.ucsd.edu/~sbuss/ResearchWeb/ikmethods/iksurvey.pdf), includes the contributions of coupled joints and reduces steps that increase the error. It respects [joint limits](https://github.com/moveit/moveit2/blob/2.15.3/moveit_kinematics/kdl_kinematics_plugin/src/kdl_kinematics_plugin.cpp#L435-L521). A local search can miss a reachable pose. Try a different seed, intermediate positions or more frames before changing physical limits.

The base timeline includes video frames, target times and joint keys. A point on a rotating link can leave the requested line between keys. With refinement Feta [checks between solved poses](https://github.com/moveit/moveit2/blob/2.15.3/moveit_core/robot_state/src/cartesian_interpolator.cpp#L219-L271) at one quarter, half and three quarters of each interval. It bisects failing intervals and solves again for up to six rounds. These checks sample the interpolated rig. File precision, untested times and real mechanisms can introduce additional error.

A solve supports up to 4,096 keys per control and 40,000 control keys total. The underlying motion limits also apply, including 16,000 playback samples and 200,000 joint samples per check. Shorten the clip or reduce the frame rate if the budget is exceeded. Verify speed, loads and machine safety separately.
