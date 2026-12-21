# Route an arm between tool positions

Tell Feta where a point on a moving part must be at specific times. Add orientations if the part must face a particular way. Feta solves the joint values at those stops, then looks for a route around the obstacles you specify.

![Relay 03 following a planned route over two guards with live tool coordinates and a clearance chart](images/gallery/relay-goals.jpg)

## Move a carriage over a stop

From the repository root, use fresh output paths.

```sh
cargo build --release --locked
F=target/release/feta
mkdir -p out
$F route-joints examples/motion/scene.json examples/motion/stop-goals.json --review -o out/stop
```

The [request](../examples/motion/stop-goals.json) starts both sliders at zero as a guess. It asks the carriage to start 30 mm above the rail, move 1.35 m along X in 2.5 seconds and hold for half a second. The direct move hits a stop. Feta chooses when and how far to lift.

```json
{
  "controls": ["feed", "lift"],
  "goals": {
    "part": "slide",
    "point": [0, 0, 0],
    "targets": [[0, 0, 0.03, 0], [2.5, 1.35, 0.03, 0], [3, 1.35, 0.03, 0]]
  },
  "plan": {
    "name": "Deliver above the rail",
    "duration": 3,
    "fps": 24,
    "joints": [
      {"id":"feed","kind":"slider","axis":[1,0,0],"keys":[[0,0]],"limits":[0,1.35]},
      {"id":"lift","kind":"slider","axis":[0,1,0],"parent":"feed","parts":["slide"],"keys":[[0,0]],"limits":[0,0.48]}
    ],
    "checks": [
      {"kind":"clearance","a":["slide"],"b":["stop"],"min":0.01,"probe":0.25},
      {"kind":"clearance","a":["slide"],"b":["rail"],"min":0.01,"probe":0.1}
    ]
  }
}
```

Open `out/stop/review.html` offline. Choose **Original** and **Closest** to find the collision. Switch to **Alternative** and play the detour. Choose a goal to jump to its exact time. The diamond marks the requested position and the dot marks the solved point. Hover over the goal menu for the target coordinates. Editing the plan hides the saved measurements until you undo the edit or run the planner again.

## Pick up, scan and deliver

The [Relay 03 agent](../examples/agents/relay.py) adds a scanner and two guards to the [Reach arm](../examples/motion/reach.json). Its [six goals](../examples/motion/relay-goals.json) specify the crate centre and rotation at arrival and departure from each station. All three controls have a single zero key. A driven wrist keeps the crate level.

```sh
python3 -B examples/agents/relay.py "$F" -o out/cell
$F route-joints out/cell/scene.json out/cell/request.json --review -o out/solved
$F animate out/cell/scene.json out/solved/motion.json -o out/replay
$F video out/solved/model.glb --play --storyboard examples/motion/relay-film.json --director out/director.html
```

In `out/solved/review.html`, select **Alternative** and jump to **Goal 3**. At 3.5 s the crate faces 90° away from its starting direction. It waits over the scanner until 4.5 s, crosses the second guard and reaches the dock at 7.5 s facing the opposite direction. The crate is attached to the tool throughout. The scanner is a visual station.

The direct moves hit both guards. On the example run, Feta added two intermediate poses for each crossing. Over 593 playback samples the minimum gap was 26.58 mm to the guards (20 mm required) and 9 mm to the platforms and scanner (8 mm required).

The illustration uses custom labels and a chart capped at the 90 mm probe distance. The native storyboard films the same animation without those overlays.

Open `out/director.html` to adjust the [five shots](../examples/motion/relay-film.json). With FFmpeg installed, replace `--director out/director.html` with `-o out/relay.mp4` to render the eight-second transfer. To change a station, copy the goals file, edit the matching arrival and departure rows, then rerun the Python command with `--goals my-goals.json` and a new output path.

## Specify your own goals

Use the usual [joint planner fields](joint-paths.md#specify-the-route) with a `goals` object. Distances are in metres even when the scene uses millimetres.

| Field inside `goals` | Meaning |
| --- | --- |
| `part` | Exact name of one moving part. Each control must affect its joint chain, directly or through a drive. |
| `point` | XYZ of the point attached to that part, in world coordinates on the unposed model. |
| `targets` | 2 to 256 rows of `[seconds, x, y, z]` in world coordinates. Start at zero and end at plan duration. Times must increase and remain distinct at glTF float precision. |
| `tolerance` | Maximum position error, positive and at most 10⁹ m. Defaults to 0.001 m. |
| `orientations` | Optional world rotation from rest for each row. Feta normalizes each nonzero `[x,y,z,w]` quaternion. Identity is `[0,0,0,1]`. |
| `angleTolerance` | Maximum angular error, greater than zero and at most 180°. Defaults to 0.5° when orientations are present. Omit it for position-only goals. |

**Only the stops constrain the tool pose.** Stops keep their requested times by default. With [joint timing](joint-timing.md) in `stretch` mode, use `scheduledTime` on each successful sample for its actual arrival. Control keys serve as solver guesses, even at time zero. Include the current tool pose as the first goal. Repeat a pose at two times for a hold. Between stops the tool can move or turn freely. For a prescribed path throughout the move, use [inverse kinematics](inverse-kinematics.md). To fix the joint values themselves, omit `goals` and use [joint poses](joint-paths.md).

## Check a plan before replaying it

Agents can pass the same request to `plan_joint_path` over JSON Lines or MCP. Include `ifRevision`. Check `report.pass` before sending `motion` as `plan` to `simulate_motion` or `animate` with the same revision and groups. Planning leaves the scene unchanged.

- `report.goals.samples` lists the target, actual pose, error, control values and solver effort at each attempted stop. `maxError` uses metres and `maxAngleError` uses degrees. `goals.pass` covers the stops only. A route between them can still fail.
- After fitting all stops, `seed.json` contains the direct joint moves between them. On success `motion.json` and `model.glb` contain the checked route. The review compares those direct and planned moves. For a failed fit the seed retains the input plan.
- On failure the CLI exits nonzero and agents receive `motion: null` for a valid search. `unreachable` means the attempted fits missed a tolerance. Check the rest point, limits and requested rotation. `blocked` means candidates within tolerance failed a declared clearance. Inspect the witness in `report.blocked`. Stop indices in the report start at zero. For `exhausted` and `checks_failed`, see [route diagnostics](joint-paths.md#read-the-results).

## How Feta selects a pose

For each stop Feta tries damped least squares from the previous solution, authored keys, the middle of the joint ranges, two opposite limit combinations and eight repeatable samples. It prefers the first valid pose with a clear direct move. Otherwise it keeps the first valid endpoint and [searches for a detour](joint-paths.md#how-it-works-and-where-it-stops). This follows the idea of [trying alternate starting poses](https://github.com/moveit/moveit2/blob/2.15.3/moveit_core/constraint_samplers/src/default_constraint_samplers.cpp#L647-L697) and [checking candidate poses](https://github.com/moveit/moveit2/blob/2.15.3/moveit_ros/move_group/src/default_capabilities/kinematics_service_capability.cpp#L70-L79) in [MoveIt 2.15.3, 18 November 2026](https://github.com/moveit/moveit2/commit/900e0e42a80d4d096e60864316a16640b0fe9372).

The search is bounded and does not revisit earlier choices. Another starting guess may work. Feta verifies goal tolerances on its baked timeline before export. Float rounding during GLB export and playback can introduce additional error. Leave a margin. Only declared surface pairs are checked. Verify self-collision, speed, acceleration, loads and machine safety separately.
