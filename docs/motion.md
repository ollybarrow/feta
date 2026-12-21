# Animate a model

Feta builds one named glTF or FBX clip from a native scene or a semantic snapshot. Give the agent the original source, an animation brief and the Feta executable. Keep the plan beside the source. All motion, geometry, export and pose sampling run locally in Rust.

Use the [3D path planner](motion-paths.md) to find a route from a destination and required gap. Enable [turns](motion-turns.md) to fit through narrow openings. Replay the resulting sliders and hinge here.

To keyframe a model visually, use the [3D motion editor](motion-editor.md). Choose a scene, snapshot or static GLB and optionally a hinge and slider plan. Export the edited JSON and run the native checks below.

When several moving assemblies share a workcell, [coordinate their paths](motion-coordination.md). Specify travel frames or [speed and acceleration limits](motion-ramps.md) for each route. Feta inserts waits and bakes the synchronized slides and turns.

To [set joint speed and acceleration limits](joint-timing.md), add `timing` to a joint route. Keep fixed deadlines or allow longer moves and inspect the peak rates offline.

To visit timed tool positions and let Feta choose the joint angles and route around obstacles, use [Cartesian goals](cartesian-goals.md).

To keep the joint poses at pickup and delivery and let Feta find a way past an obstacle, use [joint path planning](joint-paths.md). Include clearance checks for each pair of surfaces that must stay apart.

When you know where a tool should go and how it should turn, use [inverse kinematics](inverse-kinematics.md) to calculate the joint keys. You can refine the motion between frames and replay it here.

To reserve space across the entire move, [export a motion envelope](motion-envelope.md). Use the resulting boxes as obstacles when planning another route.

To locate a collision in time, run [clearance review](motion-review.md) on a literal plan. Inspect the closest pair at each sample, including optional steps between frames, and compare an alternative before baking it.

Use [animated product films](animated-films.md) to preview a motion plan at a camera cut or turn an accepted GLB into an MP4.

## Try a repair

From the repository root after a release build, run the following commands with new output paths.

```sh
F=target/release/feta
mkdir -p out
$F animate examples/motion/scene.json examples/motion/plan.json --repair -o out/slide
$F pose out/slide/model.glb --time 1 -o out/peak.glb
$F render out/peak.glb -o out/peak
```

The first stroke hits the stop. Read the witness points in `out/slide/report.json`. The next stroke keeps the required gap and passes the travel and loop checks. Change the slide width with `--set width=0.26` and see which stroke passes. The rail height follows the width.

## Plan and replay

```sh
feta animate SOURCE.json|MODEL.glb [PLAN.json] --editor NEW.html
feta animate SOURCE.json PLAN.json [--set name=value]... [--repair] [--standard | --fbx] -o NEW_DIR
feta pose NEW_DIR/model.glb --time 0.5 -o frame.glb
feta render frame.glb -o views --camera camera.json
feta animate SOURCE.json NEW_DIR/motion.json -o replay
```

- The default is full-detail Packed. Add `--standard` for core glTF. The original named mesh nodes, materials and attributes are kept. Static readers see the first pose. Use `pose` on a Feta clip to freeze a time in seconds. Times beyond the end hold the last pose.
- Use `--fbx` with a native source to deliver [animated FBX](asset-formats.md#include-motion). Feta runs clearance checks on the unquantized geometry. Use GLB with `pose` or an imported GLB source.
- Success writes `model.glb` or `model.fbx`, `report.json`, the effective `motion.json` with accepted inputs and a static `snapshot.json` including any parametric edits. Replay against the **original** source with the same export profile. Keep the original plan for alternate repairs. Inputs are never overwritten.
- Failing tests return a nonzero exit code and write only the report. Invalid input returns a JSON error on stderr. Use new output paths for retries.
- Required fields are `name`, `duration` in seconds (0.001–120), integer `fps` (1–120) and `joints` (1–120 entries). Optional fields include [parameters, dimensions, semantic edits and constraints](parameters.md), `checks` and `repairs`. All coordinates are in the rest model's world space, in metres, Y up.

## Define a joint

Each joint has a unique `id`, a `kind`, optional `parent` joint ID and a `parts` array. Use exact names, `prefix*`, `@group` with descendants, `role:roleName` or `part:literal`. Selectors form a union. Subtract any selectors in `except`. Keep the final selections disjoint. Unassigned parts stay fixed. A joint without parts must have children. Group relationships aid selection. Only a joint's explicit parent drives motion. A lock protects source geometry from edits and allows reversible poses.

These independent examples show the available fields.

```json
{"id":"arm","kind":"hinge","parts":["arm.*"],"except":["arm.pin"],
 "pivot":[0,0.3,0],"axis":[0,0,1],"limits":[-30,30],
 "ease":"smooth","keys":[[0,0],[1,25],[2,0]]}
```

- **Hinge** rotates around the line through `pivot` along a nonzero `axis`, in right-handed degrees. Use it for an axle, steering post or pivot. Key angles are unwrapped. A linear 0 to 1080 makes three full turns. Keep every change below 180 degrees per sample.
- **Slider** translates along its normalized `axis`. Values are metres from rest. A child joint's pivot and axis move with the parent. Bind a whole assembly once and use nested joints for independent movement.
- **Keys** are increasing `[seconds,value]` pairs. Hold the first and last values outside their times. The default `ease` is `linear`. Use `smooth` for cubic easing to rest at each key. A single key holds a fixed pose. Replace keys and easing with `"drive":{"joint":"arm","ratio":-0.5,"offset":5}` to couple motion to another joint's scalar value. The default offset is zero.

```json
{"id":"rod","kind":"slider","parent":"arm","parts":["rod"],
 "axis":[0,1,0],"keys":[[0,0],[1,0.045],[2,0]]}
```

- **Link** keeps two attachment points connected. Its `pivot` follows the parent and its `end` follows the joint named by `to`. An omitted parent or target stays in world space. It rotates and scales the selected geometry only along the line between anchors, preserving cross sections. Select a spring, bellows or other part allowed to stretch. Keep rigid hardware on its respective joint. Links have no keys, drive, axis or children. Their scalar value is current length in metres.
- **Limits** are optional inclusive `[minimum,maximum]` bounds in the joint's units. Violations fail the run. Dependencies can be listed in any order and must be acyclic.

```json
{"id":"bellows","kind":"link","parent":"arm","to":"rod",
 "pivot":[0,0.5,0],"end":[0,0.35,0],"parts":["rubber.*"],"limits":[0.08,0.17]}
```

## Prove the movement

Add checks suited to the actual assembly. All specified tests and joint limits must pass. Feta samples at the export frame rate, authored key times and both endpoints. Reports include each joint's scalar extrema, span and first limit violation. Use at most 256 checks, 16,000 sample times and 200,000 joint samples.

```json
{
  "checks": [
    {"kind":"travel","joint":"arm","min":20,"max":30},
    {"kind":"displacement","part":"rod","point":[0,0.35,0],"axis":[0,1,0],"min":0.005},
    {"kind":"attachment","a":"rod","b":"rubber.boot","anchor":[0,0.35,0],"max":0.0001},
    {"kind":"clearance","a":["rod"],"b":["housing.*"],"min":0.001,"probe":0.01},
    {"kind":"loop","max":0.00001}
  ]
}
```

- `travel` checks peak-to-peak scalar span. `displacement` measures the projected span of a rest point carried by one exact part along a fixed world axis. Both require a minimum and accept an optional maximum.
- `attachment` compares a rest anchor carried by two exact part names. Optional `anchor_b` gives the second rest point if different. Use real mounting points. This tests relative motion of anchors, so inspect the fit of the original surfaces too.
- `clearance` checks triangle surface gaps between two disjoint arrays of selectors. It decodes the selected exported rest meshes, including Packed precision. A touch or crossing fails even with `min: 0`. The report gives the closest pair and witness points within `probe`, which defaults to `min`. A null nearest result means no surface came within that radius. Narrow selections to relevant surfaces, excluding intentional contacts. Up to 10 million pair samples are allowed per attempt.
- `loop` compares every joint's first and last composed transform. The tolerance covers origin drift in metres and direction vector error, including scale. Whole turns close correctly.
- These are **sampled kinematic checks**. Small interpolation and float rounding differences are possible in viewers. Check close-ups using exported poses. Increase fps for fast or tight motion. Surface tests can miss complete containment or crossings between samples. They check the specified pairs only. Feta does not simulate forces or road dynamics.

## Retry without changing acceptance criteria

For example, use `"parameters":{"stroke":0.09}`, reference `"$stroke"` in a key and supply `"repairs":[{"stroke":0.075},{"stroke":0.06}]`. With `--repair`, Feta tries up to 16 alternatives in order after the requested run fails. Each alternative starts with the original bindings and overrides the named numeric inputs. Only key values and drive coefficients can change. Geometry, times, pivots, limits and checks stay fixed. Require a meaningful minimum travel so a stationary result cannot pass. The first passing attempt wins. A structural error needs a corrected plan.

For agent workflows, inspect the report, render both the rest and extreme poses and verify the actual moving meshes. Keep the report, plan, source and final GLB together.
