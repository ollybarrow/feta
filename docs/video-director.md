# Direct a film in 3D

Orbit the model, click a part to follow it and scrub across cuts. The shot director runs offline in a browser with WebGL 2. It exports the [same storyboard](video.md) Feta accepts for frame proofs and movies. A collaborator can change the framing without installing Feta.

![Feta’s shot director showing the Ember camera, key controls and a four-shot filmstrip](images/gallery/ember-director.png)

## Try the Ember camera

Build the CLI with `cargo build --release --locked`. From the repository root, combine the [camera model](../examples/video/ember-studio.json), [lens motion](../examples/video/ember-motion.json) and [four shots](../examples/video/ember-action.json).

```sh
export PATH="$PWD/target/release:$PATH"
mkdir -p out
ember_video() {
  feta video examples/video/ember-studio.json \
    --motion examples/video/ember-motion.json "$@"
}
ember_video --storyboard examples/video/ember-action.json --director out/ember.html
```

Open `out/ember.html` locally. The file includes 152 mesh instances, part names, camera settings and motion tracks. Anyone with the file can extract this geometry. Check it before sharing. The CLI requires a new output file.

1. Select the first shot and choose **End**. Change **Yaw** to −54° and **Anchor X** to 48%. Scrub to frame 13 to check the lens extension.
2. Play through the cut at frame 17. Shot 02 follows **Lens glass** as it retracts. Use **Guides** to check the framing.
3. Try a different subject by clicking the grip or choosing **Rubber grip** under **Focus**. Undo restores the lens shot. Only parts with a unique name can be tracked. **Fit model** returns to the whole model. Changing focus centres the shot and resets both zooms.
4. Choose **Export JSON**. Save the download as `out/storyboard.json`. Changes stay in this tab until you export. Reload saved cuts with **Open JSON**.

```sh
ember_video --storyboard out/storyboard.json --frame 13 -o out/extended.png
ember_video --storyboard out/storyboard.json -o out/ember.mp4
```

Only the last command needs FFmpeg with libx264. An agent can also pass the downloaded object as `storyboard` to `video_frame` with the same model revision and motion plan.

## Frame and cut

| Control | Result |
| --- | --- |
| **Start** or **End** | Seek to a key. Drag to orbit or scroll to zoom. Editing from a middle frame selects the nearer key. A one-frame shot shows only Start. |
| Shift-drag | Move the anchor for the whole shot. You can also enter percentages from the top left. |
| **Hold**, **Push in**, **Orbit** | Derive the end key from Start. Hold keeps the pose, Push in raises zoom by 35% up to 20×, Orbit makes a linear full turn. A moving preset extends a one-frame shot to two seconds. |
| **Frames** and **Easing** | Set the cut length and choose smooth or linear interpolation. Whole linear turns leave out the repeated last pose. |
| **Add shot** | Insert a two-second hold after the selected shot. Duplicate copies all settings. The arrows beside the trash button reorder shots. |
| Timeline | Select a thumbnail, drag the playhead, use the left and right keys to step or press Space outside the controls to play and pause. The counter shows minutes, seconds and frame within the second. |
| Undo and redo | Restore the storyboard and playhead. A drag counts as one edit. |

For other models, run `feta video MODEL.glb --preset orbit --director out/turn.html`. Scenes and snapshots also work. Use `--play` to replay a Feta animated GLB, or supply `--motion PLAN.json` to animate a static source. Use `--size 1080x1920` for vertical framing or `--4k` for UHD.

## What carries through

- The camera uses Feta's orthographic projection and one fit across the whole shot. A close-up follows the posed part's bounding-box centre. The fit stays based on the first model pose.
- The motion clock runs through cuts, then holds the last pose. Reordering or retiming cuts changes which poses appear in each shot. The clip is sampled at the storyboard frame rate, so an imported plan must keep that rate for animated models. The download contains only the storyboard. Keep the source model and [motion plan](animated-films.md).
- The viewport uses a simplified material shader, vertex-sampled colours and opaque surfaces. Check transparency, textures, light, shadows and final framing with a native frame proof. Apply the [realism pass](realism.md), [labels](video-editor.md) or [render passes](render-passes.md) in a separate command with the exported storyboard. The director always includes the entire shot list.
- Limits include 128 shots, ten minutes, 256 KiB of storyboard JSON, 16,384 mesh instances, 48 MiB of raw geometry and 64 MiB of HTML. Animated exports allow up to 600 seconds of motion, one million mesh samples and four million node samples including frame zero. Shorten the motion clip or reduce its output frame rate for large assemblies.

The controls follow [Three.js OrbitControls](https://threejs.org/docs/pages/OrbitControls.html) and [orthographic zoom](https://threejs.org/docs/pages/OrthographicCamera.html) as of [r187, 30 October 2026](https://github.com/mrdoob/three.js/releases/tag/r187). Like [Blender's camera markers](https://github.com/blender/blender/blob/v5.3.1/source/blender/editors/animation/anim_markers.cc#L2100-L2118) in [5.3.1, 7 December 2026](https://github.com/blender/blender/commit/6dba84d904e6d8ed72ba6c96396bd0417bf821b5), a cut switches the view at a specific frame. Feta derives those frames from shot lengths. The page uses native WebGL and requires neither application.
