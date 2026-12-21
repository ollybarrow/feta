# Coordinate moving assemblies

When two carriers need the same space, give Feta both paths. It can stop one carrier partway along its route, let another pass and resume the move. The scheduler finds the earliest finish for two to four payloads on a shared frame clock. Each retains its shape and prescribed motion on each leg. For rotating payloads, try [two carriers on intersecting arcs](motion-rotors.md).

![The Relay 02 carriers at the intersection with their timing lanes and sampled gap](images/gallery/junction-schedule.png)

## Try the crossing

The [Relay 02 scene](../examples/motion/junction.json) has two 12-part carriers and 23 stationary parts. Each carrier travels 640 mm in three seconds. At full speed they would occupy the centre together. The [request](../examples/motion/junction-schedule.json) asks for an 8 mm gap.

```json
{
  "payloads": [
    {"id":"Amber", "parts":["Amber *"], "waypoints":[{"offset":[0.64,0,0], "frames":36}]},
    {"id":"Teal", "parts":["Teal *"], "waypoints":[{"offset":[0,0,0.64], "frames":36}]}
  ],
  "clearance": 0.008,
  "fps": 12,
  "probe": 0.05
}
```

Run from the repository root with a release build and a new output directory. The optional film needs FFmpeg and uses the [three-shot storyboard](../examples/motion/junction-film.json).

```sh
F=target/release/feta
mkdir -p out
$F coordinate-motion examples/motion/junction.json examples/motion/junction-schedule.json \
  --review -o out/junction
$F video out/junction/model.glb --play --storyboard examples/motion/junction-film.json \
  -o out/junction.mp4
```

Open `out/junction/review.html` offline in a WebGL 2 browser. The page starts at 1.5 seconds in **Scheduled**. Teal has travelled 160 mm and is waiting. Amber is passing through the centre.

1. Switch to **Together** to see the collision at the same time. **First conflict** jumps back to the earliest overlap of the expanded boxes, about 0.759 s. This can fall between measured mesh samples.
2. Choose **Scheduled** and click **Next wait**. Teal pauses at frame 9 and resumes at frame 27. Click **Resume** to jump to the end of the wait. Drag on either lane to scrub. Green means moving, orange waiting and grey parked.
3. On the first clearance check, choose **Closest** and **Zoom to pair**. The smallest sampled carrier gap is about 9.15 mm. All three checks pass over 55 poses. Amber arrives at 3 s, Teal at 4.5 s.
4. Click a payload name to select a part in the [motion editor](motion-editor.md). Editing the keys hides the timing and measurement evidence. Undo to restore it. To obtain a new checked schedule, revise the request and run the command again.

## Describe your own paths

Use `feta coordinate-motion SOURCE.json|MODEL.glb REQUEST.json [--review] -o NEW_DIR` with a scene, semantic snapshot or static GLB. As in [route planning](motion-paths.md), offsets and distances are **metres**, even when a scene declares millimetres.

| Field | Meaning |
| --- | --- |
| `payloads` | Two to four rigid groups, each with a unique `id` of 1–100 UTF-8 bytes. |
| `parts` | One to 1,024 selectors per payload. Use names, prefixes like `Amber *` or native semantic groups. Selections must be disjoint. |
| `waypoints` | One to 16 legs. Start at zero. Give each destination as an XYZ `offset` from rest. Change the offset, the angle or both on each leg. Use positive integer travel `frames` per leg, up to 240 total per payload. With `limits`, each frame count is an optional minimum. |
| `limits` | Optional per payload. Set [speed and acceleration limits](motion-ramps.md) for automatic timing, planned braking and waits at rest points. |
| `turn` | Optional per payload. Set a nonzero `axis` and a rest-space `pivot`. Only payloads with this field take an `angle` on every waypoint. Use signed degrees from rest within ±3600° and a maximum change of 90° per travel frame. |
| `obstacles` | Omit to include every stationary part. A list selects up to 1,024 stationary selectors. An empty list ignores all stationary geometry. Moving groups always avoid one another. |
| `clearance` | Required nonnegative gap. Even at zero, box contact blocks the move. |
| `fps` | Shared integer frame rate from 1 to 120, default 24. |
| `probe` | Optional radius for sampled surface measurements, at least `clearance`. Defaults to the required gap plus the larger of 10% of the gap and 1 µm. |

## Use the result

- `model.glb` is the scheduled animation. Replay the editable `motion.json` with [animate](motion.md) against the same source. `report.json` records the sampled mesh checks required for export.
- `baseline.json` starts everyone together. **It can collide.** It holds the last poses to match the scheduled duration for comparison. Only the scheduled move is baked.
- `schedule.json` records `nominalFrames` for the longest uninterrupted path, `frames` for the scheduled duration and `delayFrames` for the difference. A four-frame move has five poses including time zero. Each row in `progress` gives the travel frames completed by each payload in input order.
- Each payload lists arrival frames per waypoint, its finish and its waits. A wait starts at `startFrame` and motion resumes at `endFrame`. Time parked after arrival is excluded. `baselineConflicts` gives the first pair of conflicting parts and fractional frame for each affected pair of payloads.
- `--review` adds the self-contained comparison page. Its [clearance chart](motion-review.md) samples the meshes. The swept warning remains visible on **Together** even if a crossing falls entirely between samples.

For [MCP or JSON Lines](agent-interfaces.md), load the native scene, then call the read-only `coordinate_motion` tool with the request object under `request`, optional `groups` and the current `ifRevision`. Inspect `schedule`, compare `baseline` and `motion` with `review_motion`, then pass `motion` as `plan` to `simulate_motion` and `animate` at the same revision. The scheduling tool itself performs box checks only.

## What the checks cover

Every tick, each unfinished payload either advances one travel frame or waits. Arrived payloads remain in place. Feta sweeps the relative translation of every moving pair over the whole interval against expanded, axis-aligned part boxes. For [turns](motion-rotors.md), Feta bounds both rotating boxes over shared time intervals. The reported frame of a potential conflict can precede actual contact. Fixed obstacles are checked over each entire leg. Native bounds include both the source and the decoded Packed geometry. The report includes the largest numerical margin as `maxGuard`.

When simultaneous starts conflict, A* searches joint progress. The longest remaining travel time is a lower bound on the remaining ticks. This minimizes the last arrival within the chosen paths, whole-frame waits and conservative box constraints. The boxes can exclude valid tight fits. By default, each leg interpolates offsets and optional angles linearly and stops are instantaneous. With [motion limits](motion-ramps.md), a payload accelerates and brakes on each leg and can wait only at the start or at a waypoint. Neither mode simulates loads or certifies machine safety.

If a stationary part blocks a leg, change the waypoints or use [route-motion](motion-paths.md) to investigate a detour. If no schedule works, try a different path or finer timing. Limits include 32,768 selected part pairs, 100,000 search states, 12 million box tests, 10 million sampled pairs and a 120-second clip. A budget error leaves feasibility undetermined.

The joint progress representation follows the fixed-path coordination problem described by [Akbari, Sidorenko and Thunberg](https://arxiv.org/abs/2611.14299) (preprint, 10 November 2026, [§II](https://arxiv.org/pdf/2611.14299#page=3)). Feta uses its own discrete A* search and per-part sweeps. For comparison, [LaCAM3’s step validator](https://github.com/Kei18/lacam3/blob/1c3ecf8ade40298f16047544634e9c0c1cf3b93c/lacam3/src/post_processing.cpp#L23-L52) checks shared vertices and swaps on a graph. Two 3D paths can also intersect between distinct endpoints.
