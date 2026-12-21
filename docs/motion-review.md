# Find and compare collisions in 3D

A straight transfer pushes the [Pulse 25 synthesizer](../examples/motion/passage.json) into a scanner. A quarter turn fits it through the opening. Compare the two moves on the same geometry, inspect the nearest points and export a plan for native checks.

![The closest pair on a blocked transfer, with the contact marked in 3D and the failing samples shaded below](images/gallery/clearance-review.png)

## Try the comparison

From the repository root, use new output paths. The [straight plan](../examples/motion/passage-blocked.json) and the [turning plan](../examples/motion/passage-clear.json) each check 13 moving parts against 14 scanner parts.

```sh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
mkdir -p out
feta review-motion examples/motion/passage.json examples/motion/passage-blocked.json \
  --compare examples/motion/passage-clear.json --substeps 2 -o out/review
```

1. Open `out/review/review.html` locally in a WebGL 2 browser. The first sampled contact is at **1.292 s**. The reticle marks the Pulse shell against the far scanner housing. Use **Zoom to pair**, drag to orbit, then press **Fit**.
2. Drag on the chart or focus it and use the arrow keys. The dashed line marks the required 8 mm gap. Red samples fall short or touch. The arrows beside the time range jump to the worst sample in each failing run. Hollow dots mean the nearest gap exceeds the probe.
3. Choose **Alternative** to compare at the nearest sample at the same fraction of the clip. Select **Closest**. Turning sideways leaves **8.5 mm** at the closest of 97 samples. Use **Guides** to see the joint and trajectory.
4. Try a different angle in the [motion editor](motion-editor.md). Editing or importing a plan hides the old measurements. Undo or select a saved plan to restore its evidence. **Export motion** downloads the active plan. Rerun `review-motion` on the edit to measure it.

The review command succeeds when it can produce diagnostics, even for a collision. Check `clearancePass` and, if present, `comparisonPass`. It writes the page, `motion.json` and `report.json`. A comparison adds `alternative.json` and `comparison.json`. The plans expand joint assignments to exact part names and preserve the checks. Use [animate](motion.md) to run all checks and bake the chosen plan.

```sh
feta animate examples/motion/passage.json out/review/alternative.json -o out/accepted
```

## Review another assembly

Pass a native scene, semantic snapshot or static GLB and a literal hinge or slider plan. Include at least one clearance check. The optional second plan can change the rig, duration and timing. Keep the same checks in the same order. Use the original source again for replay.

```json
{"kind":"clearance","a":["Pulse *"],"b":["Near *","Far *"],"min":0.008,"probe":0.06}
```

Use disjoint, nonempty selections. Lengths are in metres. Contact always fails, including when `min` is zero. The search radius `probe` defaults to `min`. Increase it to see how a pair approaches the limit. Native sources use Packed geometry. Imported GLBs use their source triangles and node names.

Feta samples the endpoints, video frames and authored key times. `--substeps N` splits each interval into N equal pieces, from 1 (default) to 16. Between baked samples, Feta interpolates local hinge angles and slider offsets before composing parent transforms. This preserves the original playback path for easing and drives.

## Inspect the report as an agent

Load the scene and call [`review_motion`](agent-toolkit.md) with `plan`, optional `groups`, `substeps` and `ifRevision`. The tool is read-only. Compare two calls at the same revision. Pass the same plan to `simulate_motion` for the other checks before exporting through `animate`.

| Report field | How to read it |
| --- | --- |
| `clearancePass`, `profile`, `duration`, `sampleCount`, `substeps` | Overall sampled clearance and the settings for this plan. |
| `times` | Seconds shared by all tracks in this report. Index each report on its own clock. |
| `tracks[].checkIndex`, `pairs`, `pass` | Zero-based index in the plan’s checks, number of selected pairs and outcome for that clearance check. |
| `samples[i]` | Closest pair within the probe at `times[i]`, or `null` beyond the probe. Each hit names `a` and `b` and gives `distance`, two world XYZ `points` in that order and `pass`. |
| `closestIndex` | Earliest minimum within the probe, or `null` if no pair came within range. |
| `violations` | Runs of consecutive failures. `first` and `last` are inclusive sample indices. `worst` selects the first smallest gap in each run. |

## What the evidence covers

A brief contact can fall between samples. Use more substeps for fast movement. For a continuous conservative box check, plan the move with [route-motion](motion-turns.md). Surface distance cannot measure penetration depth or detect a fully enclosed object whose surfaces never touch. Review covers only the selected clearance checks. Export validation runs at the authored frame rate and key times, so keep the denser review results alongside the exported clip.

Each review supports up to 16,000 times, 200,000 joint samples, 32,000 clearance track samples and 10 million sampled part pairs per plan. The complete page must fit in 64 MiB.

The [OMPL motion validation guide](https://github.com/ompl/ompl/blob/2.0.3/doc/markdown/stateValidation.md#L16) explains the sampling tradeoff in [2.0.3, 9 December 2026](https://github.com/ompl/ompl/releases/tag/2.0.3). [Coal’s distance result](https://github.com/coal-library/coal/blob/v3.0.4/include/coal/collision_data.h#L1050-L1065) illustrates how two nearest points locate the measured gap in [3.0.4, 29 June 2026](https://github.com/coal-library/coal/releases/tag/v3.0.4). Feta uses its own triangle queries for both review and animation.
