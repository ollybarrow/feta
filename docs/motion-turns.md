# Turn an assembly through a narrow opening

The [Pulse 25 synthesizer](../examples/motion/passage.json) measures 320 mm across the keys. Its transfer rail runs straight through a 161 mm opening. The instrument is only 144 mm deep, so a quarter turn leaves 8.5 mm on each side.

The [request](../examples/motion/passage-route.json) gives Feta one destination, one additional travel orientation and an 8 mm minimum gap. The planner chooses where to turn and when to turn back. Remove `turn` to reproduce the blocked straight transfer.

![Tracing a point on the instrument through the gate in the offline motion editor](images/gallery/pulse-turn.png)

For several assemblies turning on prescribed paths at once, use [coordinated turns](motion-rotors.md).

## Try the transfer

From the repository root, build Feta and choose new output paths. Only the final movie command needs FFmpeg with libx264.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
mkdir -p out
feta route-motion examples/motion/passage.json examples/motion/passage-route.json \
  --editor -o out/passage
feta video out/passage/model.glb --play --storyboard examples/motion/passage-film.json \
  -o out/passage.mp4
```

1. Open `out/passage/editor.html` locally and press **Play**. Watch the **Turn** and **Move X** tracks. The pivot stays on the rail.
2. Pause halfway through. Select **Trace point** and click a key near the end of the keyboard. The dashed line shows how that point sweeps past the scanner. **Reset trace** goes back to the part centre.
3. Check `route.json` for each angle and offset. In `report.json`, inspect the closest surfaces and the sampled gap. After changing any key, [export and check the edit](motion-editor.md). To repeat the continuous box checks, replan from the request.

## Specify a turn

Pass this request to [`route-motion`](motion-paths.md) or use it as the `request` argument to `plan_motion_path` on a live scene. For agents, pass the resulting `motion` to `simulate_motion` as `plan` at the same revision before baking it with `animate`.

```json
{
  "parts": ["Pulse *"],
  "waypoints": [[0.62, 0, 0]],
  "bounds": [[0, 0, 0], [0.62, 0, 0]],
  "turn": {"axis": [0, 1, 0], "pivot": [-0.31, 0, 0], "angles": [90]},
  "clearance": 0.008,
  "duration": 4,
  "fps": 12
}
```

| Field | Meaning |
| --- | --- |
| `turn.axis` | A nonzero XYZ direction, normalized by Feta. Positive angles follow the right-hand rule. Y is up. |
| `turn.pivot` | A point on the rotation axis in world metres at rest. It moves with the slider offset. The entire selection shares this pivot. |
| `turn.angles` | One to eight distinct, nonzero orientations in degrees from rest, between −180 and 180 inclusive. Translation at 0° is always available. |
| `turn.atWaypoints` | Optional required orientation for each destination, either zero or one of the listed angles. Defaults to zero at every waypoint. |

For a sideways delivery, add `"atWaypoints": [90]` inside `turn`. To require a quarter turn at the loading pad before moving, set `waypoints` to `[[0,0,0],[0.62,0,0]]` and `turn.atWaypoints` to `[90,0]`. Repeated offsets require a different orientation. Angles are unwrapped. Going from −90° to 90° crosses 0°. Choose the sign of a half turn to control its direction.

The [translation bounds](motion-paths.md#plan-another-move) constrain the pivot offset. Corners can swing outside those bounds. Include physical workspace walls in the obstacle selection. A part excluded from that selection can be crossed.

## Read the result

- `route.json` gives each pose's `offset`, `angle` and `time`. `waypointIndices` still identifies the required poses after extra keys are inserted. A direct attempt turns first, then translates. `blockedLegs` identifies a blocking pair for each failed direct attempt.
- `length` counts translation in metres. `rotationDegrees` sums absolute angular travel. For timing, Feta adds each turn's arc length at `turn.radius`, the farthest distance from the axis to any moving box corner. A pure turn has zero translation.
- When needed, the innermost joint in `motion.json` is a hinge called **Turn**. It owns the moving parts and inherits all slider translations. A pure rotation needs no slider. The hinge limits cover the allowed angular range. Editing keys can invalidate the planned intervals and gap.

## What the planner checks

Each travel orientation has its own set of forbidden translations. A* can slide within a layer or rotate in place between adjacent layers. Every final edge is checked against every relevant moving and fixed pair. Shortcuts stay within one orientation. This uses the idea of discrete headings with slides and in-place turns from [Nav2 motion primitives](https://github.com/ros-navigation/navigation2/blob/1.5.4/nav2_smac_planner/lattice_primitives/README.md#L41-L44) in [1.5.4, 12 December 2026](https://github.com/ros-navigation/navigation2/releases/tag/1.5.4).

For each angular interval of at most 10°, Feta bounds the entire arc of every moving box corner. Each coordinate follows a constant plus sine and cosine terms, so Feta checks both endpoints and all interior extrema analytically. Compare the more general [pbrt motion bounds, 24 August 2024 revision](https://github.com/mmp/pbrt-v4/blob/5a28e28a5373b97e3144f050138f57572f24674b/src/pbrt/util/transform.cpp#L1083-L1118). This test is independent of frame rate. Feta inserts keys at most 90° apart to preserve direction under [glTF shortest-arc interpolation, 8 December 2026 revision](https://github.com/KhronosGroup/glTF/blob/5fee79829eb718a9a62c5913de82ef0b02f81f05/specification/2.0/Specification.adoc#L3419-L3441).

The planner supports one fixed axis direction, stationary obstacles and separate slides and turns. It can reject feasible paths through concavities or gaps that require simultaneous motion. The [search limits and sampled triangle checks](motion-paths.md#what-the-checks-cover) still apply. The result describes geometric clearance. Actuator dynamics, acceleration limits and support forces need separate analysis.
