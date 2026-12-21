# Coordinate rotating assemblies

Two carriers swing through a narrow junction. Starting them together puts both in the gap at one second. Give Feta the arcs and the required clearance. It can pause a carrier mid-turn, let the other pass and export the scheduled motion as an animated GLB.

![Orbit 02 in the offline review with signed angles, waypoint markers and a scheduled wait](images/gallery/orbit-turns.png)

## Run Orbit 02

From the repository root, use a release build and a fresh output directory. The optional film uses FFmpeg and this [three-shot storyboard](../examples/motion/carousel-film.json).

```sh
F=target/release/feta
mkdir -p out
$F coordinate-motion examples/motion/carousel.json examples/motion/carousel-schedule.json \
  --review -o out/carousel
$F video out/carousel/model.glb --play --storyboard examples/motion/carousel-film.json \
  -o out/carousel.mp4
```

Open `out/carousel/review.html` offline in a WebGL 2 browser.

1. Choose **Together** and use **Jump to waypoint** to select Ruby's first stop. At 1 s Ruby has turned +90° and Azure −90°. The carriers intersect. **First conflict** goes to the first possible box overlap at about 0.435 s. The first sampled mesh contact occurs later, at frame 7.
2. Switch to **Scheduled** and choose Ruby's first waypoint again. Azure is now at −30°. Its own −90° waypoint has moved from frame 12 to frame 20.
3. Click **Next wait**. Azure pauses at −22.5° on frame 3. **Resume** takes you to frame 11. The eight-frame hold adds two thirds of a second. Ruby finishes at 2 s and Azure at about 2.67 s.
4. Choose the Ruby ↔ Azure check and click **Closest**. The closest sampled gap is 69.95 mm at 1.5 s, above the requested 8 mm. Both carriers also clear the deck. All three checks pass at 33 poses including time zero.

## Specify a turn

The [scene](../examples/motion/carousel.json) uses millimetres. The [scheduling request](../examples/motion/carousel-schedule.json) always uses **metres**. Each carrier turns about its own Y axis. The first leg takes 12 travel frames and the second takes another 12.

```json
{
  "payloads": [
    {
      "id": "Ruby",
      "parts": ["Ruby *"],
      "turn": {"pivot": [-0.225, 0, 0], "axis": [0, 1, 0]},
      "waypoints": [
        {"offset": [0, 0, 0], "angle": 90, "frames": 12},
        {"offset": [0, 0, 0], "angle": 180, "frames": 12}
      ]
    },
    {
      "id": "Azure",
      "parts": ["Azure *"],
      "turn": {"pivot": [0.225, 0, 0], "axis": [0, 1, 0]},
      "waypoints": [
        {"offset": [0, 0, 0], "angle": -90, "frames": 12},
        {"offset": [0, 0, 0], "angle": -180, "frames": 12}
      ]
    }
  ],
  "clearance": 0.008,
  "fps": 12,
  "probe": 0.1
}
```

- Set `turn.pivot` to the world point at rest and `turn.axis` to a nonzero direction. Feta normalizes the axis. Positive turns follow the right-hand rule.
- Start at zero angle and zero offset. Use absolute targets from rest. With `turn`, every waypoint needs an `angle` in degrees. Without it, omit `angle`. An offset is always required. A leg must change at least one of the two.
- Keep the angle for a straight slide, repeat the offset for a pure turn or change both together. For a screw motion around Y, try `{"offset":[0,0.03,0],"angle":360,"frames":24}` from rest. The pivot rises 30 mm during one full revolution. Feta rotates each part about the rest pivot, then applies the offset. A wait freezes both.
- Angles stay unwrapped within ±3600°. Going from 350° to 370° adds 20°. Going to 10° instead reverses 340°. Allow at least one travel frame per 90° of change. This keeps each baked step unambiguous under glTF's [shortest-arc quaternion interpolation](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#interpolation-slerp).

The usual [coordination limits and output files](motion-coordination.md) apply. Mix turning and sliding groups in the same request. In `schedule.json`, a rotating payload's `turn.angles` lines up with `arrivals` in waypoint order. Each wait includes the held `angle`. Use `motion.json` for playback. The comparison plan in `baseline.json` can collide.

Agents can load the scene and send the request to [`coordinate_motion`](agent-toolkit.md) under `request` with the current `ifRevision`. This returns the schedule and both plans without editing the scene. Run `simulate_motion` with the scheduled `motion` as `plan` at the same revision. Use [`review_motion`](motion-review.md) to compare the mesh measurements.

## What happens between frames

A rotating tip can hit an obstacle even when both endpoints and the straight line between them miss it. Feta bounds the arcs of all eight corners of each part's rest box, including extrema between the endpoints. It tests relative translation against those expanded boxes. If the boxes could touch, Feta splits the same time interval for both bodies and checks the earlier half first. Once both angular spans are at most 0.25°, any remaining overlap blocks that move. This allows two parts to traverse the same space at different times within a frame.

`baselineConflicts` records an early bound on possible box contact. The clearance chart measures actual meshes at sampled poses. Conservative boxes can reject a tight fit. The search minimizes the last arrival on the prescribed paths with whole-frame waits and instantaneous stops. To stop at waypoints with [planned acceleration and braking](motion-ramps.md), set payload `limits`. Neither mode certifies machine safety.

The use of common time intervals follows [Ferguson et al., Intersection-free Rigid Body Dynamics](https://ipc-sim.github.io/rigid-ipc/assets/rigid_ipc_paper_350ppi.pdf#page=6) (2021) and the [nonlinear collision check](https://github.com/ipc-sim/ipc-toolkit/blob/v1.6.2/src/ipc/ccd/nonlinear_ccd.cpp#L242-L252) in [IPC Toolkit v1.6.2](https://github.com/ipc-sim/ipc-toolkit/releases/tag/v1.6.2) (15 December 2026). Feta implements its own box test and has no IPC dependency.
