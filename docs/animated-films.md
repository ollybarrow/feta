# Film moving parts

Direct the camera and the product on separate timelines. A [storyboard](video.md) controls the shots. A [motion plan](motion.md) moves the parts. You can change the camera angles, crop or film frame rate without rewriting a joint.

![Ember's lens separates and returns, then its exposure dial turns](images/gallery/ember-action.gif)

## Render the Ember example

Build with `cargo build --release --locked`. For MP4 output, install FFmpeg with libx264 on PATH. PNG proofs and motion checks run locally without FFmpeg. Choose new output names.

```sh
export PATH="$PWD/target/release:$PATH"
mkdir -p out
ember_action() {
  feta video examples/video/ember-studio.json \
    --storyboard examples/video/ember-action.json \
    --motion examples/video/ember-motion.json \
    --realism cinematic --style luxury \
    --finish 'Vermilion shell=leather' --finish 'Rubber grip=rubber' \
    --finish 'Satin top plate=satin' --finish 'Lens glass=optical' \
    --protect 'Bezel indices' "$@"
}
ember_action --frame 15 -o out/expanded.png
ember_action --keyframes out/cuts
ember_action -o out/ember-action.mp4
```

The [camera model](../examples/video/ember-studio.json) has 152 parts. Six joints in the [motion plan](../examples/video/ember-motion.json) move 45 of them. The [four shots](../examples/video/ember-action.json) last 54 frames at 15 fps.

| Frames | What to look for |
| --- | --- |
| 0–16 | Three nested slides separate the lens groups by a total of 61 mm. The focusing collar rotates 120°. |
| 17–28 | The camera follows `Lens glass` as the lens reseats. Check the red index and reflections. |
| 29–39 | The dial and its engraved numbers turn together by 90°. The body index stays fixed. |
| 40–53 | The red shutter button moves 1.15 mm and returns during the final camera move. |

The exploded lens travel is illustrative. The plan checks joint limits, travel, lens displacement, a shared anchor and one clearance pair at sampled times. These checks cover the specified measurements only.

## Choose a motion source

- **Start with an editable scene, semantic snapshot or static GLB.** Use `--motion PLAN.json`. The native motion solver evaluates the plan once per invocation with its default parameter values. Failed checks stop the command before it publishes a movie, PNG or keyframe directory. For a failure report, parameter overrides or repair attempts, run `feta animate` separately.
- **Replay an accepted GLB.** Use `--play` on a Feta clip, including a Packed export. This uses the same single-clip sampler as `feta pose`. External animation layouts, skinning and morph targets are outside this workflow. Use the original plan to change the joints.
- **Keep the product still.** Omit both options. Animated GLBs retain the existing static view.

```sh
feta animate examples/video/ember-studio.json examples/video/ember-motion.json -o out/rig
feta video out/rig/model.glb --play --storyboard examples/video/ember-action.json \
  --frame 15 -o out/rig-proof.png
```

## Timing and framing

Motion time in seconds is the zero-based film frame divided by the storyboard frame rate. A cut never resets the clock. For example, frame 30 at 15 fps samples the clip at 2 seconds. The film length always comes from the storyboard. A longer film holds the last pose, while a shorter one ends partway through the motion. The motion plan's fps controls joint sampling and checks. The video fps controls delivery.

Whole-product shots keep the camera fit of the initial pose. Reduce the zoom or shift the anchor to leave room for moving parts. A shot with `focus` follows the named mesh's current bounding-box centre while retaining its original zoom curve. Check both the widest pose and the ends of each cut. Feta evaluates triangle positions, shadows, occlusion, [studio finishes](realism.md) and reference matches at the requested pose.

This version plays one continuous clip at its authored speed. To slow down a movement, edit its key times in the motion plan. Combining clips and changing speed per shot remain future work.

Feta follows [glTF animation timing and endpoint holds](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#animations) and [spherical interpolation of rotations](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#interpolation-slerp) for its LINEAR streams. The [November 10, 2026 Khronos clarification](https://github.com/KhronosGroup/glTF/commit/110adbcaffe5d0ef4863eb25b98d652322146d7c) explains shortest-path quaternion interpolation.

## Preview from an agent

1. Load a scene in [MCP or JSON Lines](agent-interfaces.md). Send `plan_video` the inline motion object under `motion` alongside the camera options. Keep the returned revision and storyboard.
2. Pass the same `motion` object to `video_frame` with the storyboard, frame index and `ifRevision`. The preview includes `motionTimeSeconds`. Both operations leave the session unchanged.
3. Save the motion object and storyboard separately. The CLI's `--plan` saves only the camera plan. Supply the motion again for proofing and encoding. CLI output records the sampled time under `motion.timeSeconds` for a PNG or the final frame of an MP4. The keyframe manifest lists each pose's time.

Run `cargo test --locked --test video_motion --test video_motion_agents` to check native and GLB playback. Add `-- --include-ignored` with FFmpeg installed to decode the exported movie and verify part positions.
