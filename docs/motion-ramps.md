# Plan acceleration and braking

Give Feta the path, the speed limit and the available acceleration. It chooses how many frames each leg needs, then checks when each carrier can move through the workcell. You can combine a slide and a turn, inspect their speed curves and export the coordinated move to an animated GLB.

![The Express 02 carriers and planned speed curves in the offline review](images/gallery/express-ramps.png)

## Run Express 02

In the [Express 02 scene](../examples/motion/express.json), Ember slides 880 mm across the conveyor while turning 180°. Cobalt approaches from the side. Its first waypoint is just behind the yellow line. Feta can hold Cobalt there while Ember passes.

Run from the repository root with a release build and a fresh output directory. The optional movie uses FFmpeg and the [three-shot storyboard](../examples/motion/express-film.json).

```sh
F=target/release/feta
mkdir -p out
$F coordinate-motion examples/motion/express.json examples/motion/express-schedule.json \
  --review -o out/express
$F video out/express/model.glb --play --storyboard examples/motion/express-film.json \
  -o out/express.mp4
```

Open `out/express/review.html` in a WebGL 2 browser. All geometry and measurements are embedded.

1. Click **Next wait**. Cobalt reaches the hold line at frame 14. The **Planned speed** panel shows zero speed and acceleration throughout the hold. **Resume** takes you to frame 22.
2. Select **Ember** in **Planned speed** and click **Closest** on the Ember ↔ Cobalt clearance check. At frame 20, Ember is halfway through the turn and the smallest sampled gap between carriers is 27 mm. The two curves peak together at 0.495 m/s and 101.25°/s. Drag either curve to inspect acceleration and braking.
3. Choose **Together** at the same frame to see the collision. The simultaneous move fails the 8 mm requirement at frames 19–23. **First conflict** goes to the earlier swept-box warning, between sampled frames.
4. Switch back to **Scheduled**. Each carrier clears the deck by at least 22 mm at the 48 sampled poses. Ember finishes at frame 40. Cobalt needs 39 travel frames and eight waiting frames, finishing at frame 47. The whole move takes seven extra frames because Ember already needed one more travel frame than Cobalt.

Check the same scheduled plan [between frames](motion-review.md) with a separate review. This samples the interpolated motion 16 times per frame interval. Across 753 poses, the smallest sampled carrier gap is **26.51 mm** at about 1.641 s. The 27 mm reading above uses only whole frames.

```sh
$F review-motion examples/motion/express.json out/express/motion.json \
  --substeps 16 -o out/express-detail
```

## Choose limits

The [request](../examples/motion/express-schedule.json) gives both carriers physical limits and leaves out frame counts. The scene uses millimetres. Scheduling always uses metres, degrees and seconds.

```json
{
  "payloads": [
    {
      "id": "Ember",
      "parts": ["Ember *"],
      "turn": {"pivot": [-0.44, 0, 0], "axis": [0, 1, 0]},
      "limits": {"speed": 0.5, "acceleration": 0.55, "angularSpeed": 110, "angularAcceleration": 100},
      "waypoints": [{"offset": [0.88, 0, 0], "angle": 180}]
    },
    {
      "id": "Cobalt",
      "parts": ["Cobalt *"],
      "limits": {"speed": 0.5, "acceleration": 0.7},
      "waypoints": [
        {"offset": [0, 0, 0.165]},
        {"offset": [0, 0, 0.66]}
      ]
    }
  ],
  "clearance": 0.008,
  "fps": 12,
  "probe": 0.065
}
```

| Pair in a payload's `limits` | What it constrains |
| --- | --- |
| `speed` and `acceleration` | Magnitude of translation velocity in m/s and acceleration in m/s² along the leg. For a turning assembly this tracks the moving pivot. |
| `angularSpeed` and `angularAcceleration` | Rotation rate in degrees/s and angular acceleration in degrees/s² around the [turn axis](motion-rotors.md). |

Supply positive values for the channels that move. For a slide with a turn, set both pairs. The same acceleration bound applies during braking. The rim of a rotating part can travel faster than its pivot.

The charts show speed in either direction. Positive acceleration means the carrier is speeding up and negative means it is braking, even on a clockwise turn. The schedule row shows the signed angle.

Each limited leg starts and ends with zero planned velocity and acceleration. The scheduler may wait at the start or any waypoint. Put waypoints where the assembly can safely come to rest. A waypoint also causes a full stop when there is no wait. To keep moving through a straight stretch, use a single leg.

An explicit `frames` value sets a **minimum** on a limited leg. Feta extends it when necessary. Each leg takes at least four frames and the full path must fit within 240 travel frames per payload. If it does not fit, lower `fps` or shorten the path. The usual [coordination limits](motion-coordination.md) apply. You can mix limited and unlimited payloads. Without `limits`, frame counts remain required, motion on each leg is linear and a wait may occur mid-leg.

## Check and reuse the result

- In `schedule.json`, find `payloads[].profile` for each limited payload. It records the limits, profile kind and one leg per waypoint. Each leg includes travel `frames`, translation `distance`, signed `degrees` and the four planned peak magnitudes. Subtract a leg's frames from its entry in `arrivals` to find its actual departure frame. Waits and time parked after arrival are separate.
- Use `motion.json` for [replay](motion.md) and `model.glb` for playback. Keep the original request to change limits or replan. The simultaneous start in `baseline.json` can collide. Editing keys invalidates the speed and clearance evidence.
- With [MCP or JSON Lines](agent-interfaces.md), load the native scene and call `coordinate_motion` with `request` and the current `ifRevision`. Inspect `schedule`, then run `simulate_motion` with the returned `motion` as `plan` at that same revision. The planning call checks swept boxes. Use [`review_motion`](motion-review.md) for sampled mesh distances.

## How timing works

For normalized time `u` from zero to one, the fraction of a leg completed is `10u³ − 15u⁴ + 6u⁵`. Translation and turn share that fraction. For a distance or absolute angle `D` and duration `T`, the peak speed is `1.875 D / T` and the peak acceleration magnitude is `10 D / (√3 T²)`. Feta chooses the shortest whole-frame duration for that curve that satisfies both channels, the frame minimum and a peak rotation rate of at most 90° per frame.

The search minimizes last arrival for those fixed durations and permitted stops. It checks the swept motion between every pair of **baked** poses. The GLB interpolates translations linearly and rotations along the shorter arc between frame samples, so its instantaneous acceleration at a key can differ from the smooth reference. The review plots the reference. Higher frame rates sample it more closely. This is kinematic planning without motor torque, loads, jerk limits or hardware safety certification.

The curve follows [Modern Robotics quintic time scaling](https://github.com/NxRLab/ModernRobotics/blob/36f0f1b47118f026ac76f406e1881edaba9389f2/packages/Python/modern_robotics/core.py#L1471-L1487) and its [shared joint progress](https://github.com/NxRLab/ModernRobotics/blob/36f0f1b47118f026ac76f406e1881edaba9389f2/packages/Python/modern_robotics/core.py#L1519-L1529). [Ruckig v0.19.4](https://github.com/pantor/ruckig/releases/tag/v0.19.4) (15 July 2026) describes [phase synchronization and cycle-aligned durations](https://github.com/pantor/ruckig/blob/v0.19.4/README.md#L169-L172) for online, jerk-limited motion. Feta implements its own offline timing and follows [glTF interpolation rules](https://github.com/KhronosGroup/glTF/blob/5fee79829eb718a9a62c5913de82ef0b02f81f05/specification/2.0/Specification.adoc#L3407-L3441).
