# Route a jointed arm around an obstacle

Set the joint positions for pickup and delivery. Give Feta a minimum gap and tell it which hinges and sliders it can move. Feta searches for a path between those poses, keeps mechanical couplings active and exports an editable [motion plan](motion.md) and animated GLB.

![Reach 04 carrying a crate through a barrier on the left and lifting over it on the right](images/gallery/reach-detour.jpg)

## Lift a carriage over a stop

Run these commands from the repository root. Choose fresh output paths for each run.

```sh
cargo build --release --locked
F=target/release/feta
mkdir -p out
$F route-joints examples/motion/scene.json examples/motion/stop-detour.json --review -o out/stop
```

Open `out/stop/review.html` offline. Select **Original** and **Closest** to see where the carriage hits the stop. Switch to **Alternative** and press **Closest** again. The lift starts and ends 30 mm above the rail. Feta adds the intermediate lift to keep the carriage at least 10 mm from both the stop and the rail.

The [request](../examples/motion/stop-detour.json) uses metres for distances, degrees for angles and seconds for time. Each `min` sets the required gap. Contact always fails. Set `probe` above the minimum to see nearby surfaces even when they pass.

```json
{
  "controls": ["feed", "lift"],
  "ease": "smooth",
  "plan": {
    "name": "Over the stop",
    "duration": 3,
    "fps": 24,
    "joints": [
      {"id":"feed","kind":"slider","axis":[1,0,0],"keys":[[0,0],[3,1.35]],"limits":[0,1.35]},
      {"id":"lift","kind":"slider","axis":[0,1,0],"parent":"feed","keys":[[0,0.03]],"limits":[0,0.48],"parts":["slide"]}
    ],
    "checks": [
      {"kind":"clearance","a":["slide"],"b":["stop"],"min":0.01,"probe":0.25},
      {"kind":"clearance","a":["slide"],"b":["rail"],"min":0.01,"probe":0.1}
    ]
  }
}
```

## Carry a crate over a barrier

The [Python example](../examples/agents/barrier.py) adds a 172 mm barrier to [Reach 04](../examples/motion/reach.json). It detects the original collision, plans a detour and checks the new motion through the JSON Lines interface. The CLI can replay the same request for an offline comparison.

```sh
python3 -B examples/agents/barrier.py "$F" -o out/cell
$F route-joints out/cell/scene.json out/cell/request.json --review -o out/solved
$F animate out/cell/scene.json out/solved/motion.json -o out/replay
$F video out/solved/model.glb --play --storyboard examples/motion/reach-detour-film.json --director out/director.html
```

The arm waits until 0.5 s, swings 180° and delivers at 5.5 s. It holds the final pose through 6 s. The wrist counter-rotates as the arm rises. The planner can change swivel, extension and lift together. The original swing puts the crate through the yellow cap. Feta inserts two intermediate poses. At four subdivisions per baked interval, the smallest sampled barrier gap is 22.59 mm across 585 poses, above the required 20 mm. The crate also stays at least 9 mm above the platforms in those samples.

Use `out/solved/review.html` to compare the two paths. Use `out/director.html` to adjust the [three shots](../examples/motion/reach-detour-film.json). To render the animation with FFmpeg installed, replace `--director out/director.html` with `-o out/transfer.mp4`.

## Specify the route

```text
feta route-joints SOURCE.json|MODEL.glb REQUEST.json [--review] -o NEW_DIR
```

Use a native scene, a semantic snapshot or a static GLB. Agents can send the same fields to `plan_joint_path` with optional `groups` and `ifRevision`. Planning leaves the session unchanged. When `report.pass` is true, send the returned `motion` as `plan` to `simulate_motion` or `animate` with the same groups and revision.

| Field | Meaning |
| --- | --- |
| `plan` | A literal hinge and slider plan with at least one [clearance check](motion-review.md). Include each pair of surfaces that must stay apart. The two selections within a check must be disjoint. Both can move. |
| `controls` | One to twelve distinct keyed joint IDs with explicit limits and nonzero ranges. Give an available lift a constant key to let Feta use it. All other joints must be constant or driven. Driven limits also restrict the controls. |
| `goals` | Optional [timed tool positions and rotations](cartesian-goals.md). When supplied, control keys are initial guesses and the goal times define the required stops. |
| `timing` | Optional [joint speed and acceleration limits](joint-timing.md). Keep fixed deadlines or allow extra time between stops. |
| `ease` | Shared curve on each output segment. Choose `linear` (default) or `smooth` to ease into and out of each key. With `timing`, omit this field or choose `smooth`. |
| `iterations` | Search attempts per obstructed leg, 1 to 4,096. Defaults to 512. |
| `substeps` | Divisions of each baked interval for a second playback check, 1 to 16. Defaults to 4. This setting is separate from the search. |

**By default every control key time fixes a pose for the entire arm.** Feta samples all controls at those times using the original easing, plus the start and end. A repeated pose creates a hold. Remove unnecessary intermediate keys before planning, especially keys that force the tool into an obstacle. Between required poses Feta replaces the original control tracks, including easing. Without `timing` it divides the available time in proportion to the length of each segment after scaling each control by its available range.

Use [inverse kinematics](inverse-kinematics.md) to follow a specific world path, [rigid assembly routing](motion-paths.md) to slide or turn one payload or [motion coordination](motion-coordination.md) to schedule multiple fixed routes.

## Read the results

- `seed.json` contains the original plan or the direct move between solved Cartesian goals. `report.json` records control order, effective bounds, required stops, search effort and each leg. A `direct` route uses straight joint moves. A `routed` result adds a detour. Each leg's `via` counts intermediate route points before large rotations are split for playback.
- A leg's `obstruction` identifies the pair, closest points, measured distance and requested minimum on the direct segment. The `fraction` is progress along the straight line in joint space. Easing can change the corresponding clock time. An `unresolved` segment ran out of subdivision depth without establishing a sufficient gap.
- On success, `motion.json` replays against the same source. `checks.json` records the checks on `model.glb`. The report's `playback` includes the additional samples. Replan after changing geometry, checks, limits or keys.
- On a failed search or check, the CLI exits nonzero with a report. With `--review` you can inspect the seed. Agents get `motion: null`. For `timing_failed`, compare the required and available time in [the timing report](joint-timing.md#read-the-result). For `unreachable`, inspect the goal errors and joint limits. For `blocked`, inspect the required pose and its obstacle. The planner cannot skip a required pose. For `exhausted`, inspect the search budget, available travel and obstacles. A path may still exist. For `checks_failed`, compare `bakedChecks` with `playback.checks`. Only clearance checks guide the search. The final animation must pass all checks.

## How it works and where it stops

Feta first tries a straight move. For a blocked leg it grows two search trees from the endpoints following [Kuffner and LaValle's RRT-Connect algorithm](https://lavalle.pl/papers/KufLav00.pdf) (ICRA, April 2000). It uses a repeatable Halton sequence, rejects steps that make no progress and checks shortcuts before removing intermediate points. The [OMPL 2.0.3 release](https://github.com/ompl/ompl/releases/tag/2.0.3) on 9 December 2026 covers the [stalled growth issue](https://github.com/ompl/ompl/blob/2.0.3/src/ompl/geometric/planners/rrt/src/RRTConnect.cpp#L116-L147).

[Coarse playback samples can miss thin obstacles](https://github.com/moveit/moveit2_tutorials/blob/05faefcfd548d2a64ae04388de09b4470128303b/doc/examples/ompl_interface/ompl_interface_tutorial.rst#L16-L27). For each candidate segment Feta bounds how far each surface could travel from the midpoint using slider strokes and hinge arcs. It excludes shared rigid motion. Where the boxes could come too close it checks triangle distances. If the gap cannot cover the possible travel, it subdivides up to 14 levels and rejects unresolved segments. Leave some margin above the minimum.

Only declared surface pairs participate. Add checks for self-collision where needed. Surface tests can miss containment. Finite precision and sampled playback can introduce additional error. Use `timing` for planned speed and acceleration checks. Verify actual playback, loads and physical safety separately.

A request can include 256 required poses and 4,096 surface pairs. Search stops at 100,000 pose evaluations, four million pair evaluations or 100 million triangle inputs to close pair tests. Output allows 4,096 keys per control and 40,000 control keys overall. Standard motion and [review limits](motion-review.md) also apply. Shorten the move or narrow the selections if needed.
