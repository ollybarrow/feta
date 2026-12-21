# Set speed and acceleration limits for an arm

How long does an arm need to lift a crate over two guards, hold it at a scanner for one second and deliver it? In [Relay 03](cartesian-goals.md), the original eight-second route needs a peak swivel speed of 113.1°/s. Set a 50°/s limit and Feta can flag the missed deadlines or extend the transfer to nine seconds. The crate follows the same detour and keeps the full scan time.

![Relay 03 crossing a guard with the original and retimed swivel profiles](images/gallery/joint-timing.jpg)

## Try it

Use fresh output paths from the repository root. Start with a [two-axis carriage](../examples/motion/stop-timed.json).

```sh
cargo build --release --locked
F=target/release/feta
mkdir -p out
$F route-joints examples/motion/scene.json examples/motion/stop-timed.json --review -o out/slide
```

Open `out/slide/review.html` offline. Select **lift**, click **Peak** on the speed chart and drag across the acceleration chart. The dashed lines show the limits. Feed acceleration sets the pace on the longest segment. The carriage arrives at 3.958 s and keeps its half-second hold. Choose a leg to jump to its arrival. Switch to **Original** to see the direct move on its requested clock. **Alternative** shows the planned detour on its new clock. Editing a plan hides the measurements until you undo or replan.

Next, run the [Relay agent](../examples/agents/relay.py), compare the plans and film the checked animation.

```sh
python3 -B examples/agents/relay.py "$F" --timing examples/motion/relay-timing.json -o out/cell
$F route-joints out/cell/scene.json out/cell/request.json --review -o out/solved
$F animate out/cell/scene.json out/solved/motion.json -o out/replay
$F video out/solved/model.glb --play --storyboard examples/motion/relay-timed-film.json --director out/director.html
```

In `out/solved/review.html`, select **Swivel** and compare goals 3 and 4. The first crossing needs about 3.49 s and the second needs 3.48 s. Each gets nine extra frames at 18 fps. Peak swivel speed drops from 113.1 to 49.9°/s and peak acceleration from 706.3 to 136.9°/s². The scanner hold moves from 3.5–4.5 s to 4–5 s. The crate arrives at the dock at 8.5 s and stays there through 9 s. The [five shots](../examples/motion/relay-timed-film.json) cover all 162 frames. For MP4 with FFmpeg installed, replace `--director out/director.html` with `-o out/transfer.mp4`.

## Set limits and deadlines

Add this [timing object](../examples/motion/relay-timing.json) as `timing` alongside `plan`, `controls` and optional `goals` in a [joint path request](joint-paths.md#specify-the-route).

```json
{
  "mode": "stretch",
  "limits": {
    "Swivel": {"speed": 50, "acceleration": 200},
    "Extend": {"speed": 0.09, "acceleration": 0.25},
    "Raise": {"speed": 35, "acceleration": 150},
    "Level": {"speed": 19, "acceleration": 95}
  }
}
```

- Include every control by ID. You can also limit driven joints such as the counter-rotating wrist `Level`. The planner applies each drive ratio before measuring travel. Joint position limits still belong on the joints.
- Give positive speed and acceleration magnitudes in degrees/s and degrees/s² for hinges or m/s and m/s² for sliders, regardless of scene units. Acceleration also limits braking. Omit the request's `ease` or set it to `smooth`.
- **fixed** (default with timing) keeps all stop times. Change the mode in `out/cell/request.json` to `fixed` and rerun `route-joints` with a fresh output directory. Both crossings exceed their three-second windows. The CLI exits nonzero and writes a diagnostic report and seed without a playable solution.
- **stretch** adds the smallest whole number of extra frames needed for each short leg. Later stops move by that delay. A leg with enough time keeps its duration, including holds and fractional-frame offsets. Update any shots or external cues tied to the old times.

## Read the result

Agents can send the same request to `plan_joint_path` over JSON Lines or MCP with `ifRevision`. Check **`report.pass`** before passing `motion` as `plan` to `simulate_motion` or `animate` on the same revision and groups. A valid search that fails returns `motion: null`. Timing can pass and playback checks can still fail.

| Field | How to use it |
| --- | --- |
| `report.status` | For `timing_failed`, inspect `report.timing.reason` and the failed legs. Allow more time or adjust the path. A route over 120 s needs a shorter clip. |
| `report.timing.legs` | Compare `required` seconds with `requestedEnd - requestedStart`. Read `start` and `end` for the proposed times. The leg's `limiter` and `constraint` describe its longest required segment. Check `segments` for the others. Holds have no limiter. |
| `report.stops` and `report.goals.samples` | Use `scheduledTime` for playback after timing succeeds. The original `time`, route search legs and `seed.json` keep the requested clock. |
| `report.timing.joints` | Compare `peakSpeed` and `peakAcceleration` with each limit. The joint's `values` correspond to `report.timing.times`, including detours and split rotations. |

## How the timing works

For distance `d` in one joint and duration `T`, Feta uses a [cubic from rest to rest](https://github.com/NxRLab/ModernRobotics/blob/36f0f1b47118f026ac76f406e1881edaba9389f2/packages/Python/modern_robotics/core.py#L1455-L1469) with [shared progress across joints](https://github.com/NxRLab/ModernRobotics/blob/36f0f1b47118f026ac76f406e1881edaba9389f2/packages/Python/modern_robotics/core.py#L1519-L1529) (Modern Robotics, 31 January 2023). For normalized time `u`, progress is `3u² − 2u³`. Peak speed is `1.5d/T` at the midpoint. The largest one-sided acceleration magnitude is `6d/T²` at either end.

The slowest requirement across all limited joints sets each segment's minimum duration. Feta sums these durations for the leg and distributes available time in proportion to them. Each waypoint is a full stop, including extra keys for long rotations. This preserves the geometric route and can take longer than blending corners. A timed request allows 40,000 joint values across all limited tracks. The planner checks deadlines on the selected route. It does not search for faster joint configurations. The input plan and direct seed must already be valid motion clips. Raise the frame rate if a hinge turns 180° or more in one sample.

[MoveIt 2.15.3](https://github.com/moveit/moveit2/commit/900e0e42a80d4d096e60864316a16640b0fe9372) (18 November 2026) supports [resampling within a path tolerance](https://github.com/moveit/moveit2/blob/2.15.3/moveit_core/trajectory_processing/include/moveit/trajectory_processing/time_optimal_trajectory_generation.hpp#L201-L207). Its [trajectory guide](https://github.com/moveit/moveit2_tutorials/blob/7f670dc846c6c0c7e6dd2cfe5018a020002a680f/doc/examples/time_parameterization/time_parameterization_tutorial.rst#L17-L29) explains why a changed path can need new collision checks. Feta keeps the chosen waypoints and rechecks the retimed animation at baked and subdivided samples.

**The limits describe the planned curve.** Acceleration can jump at a key. The plots show the outgoing value there and the incoming value at the end of the clip. The 3D view and exported [glTF animation](https://github.com/KhronosGroup/glTF/blob/5fee79829eb718a9a62c5913de82ef0b02f81f05/specification/2.0/Specification.adoc#L3407-L3441) interpolate baked samples, so instantaneous playback rates can differ. Only declared surface pairs are checked. Validate jerk, torque, loads, controller behavior and physical safety separately.
