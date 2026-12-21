# Edit tracked labels on a product film

Open one HTML file, click a moving part and write a label. Feta previews the label on every included frame, even when the part disappears behind another object. Download the resulting JSON to render a movie or send it to an agent for further edits. The editor works offline and needs no account.

![Feta’s editor showing two labels on the Ember camera with timing bars and a position picker](images/gallery/ember-editor.png)

## Make an editable preview

Build with `cargo build --locked --release`. From the repository root, use the [Ember scene](../examples/video/ember-studio.json), [storyboard](../examples/video/ember-action.json), [motion](../examples/video/ember-motion.json) and [four sample labels](../examples/video/ember-callouts.json).

```sh
export PATH="$PWD/target/release:$PATH"
mkdir -p out
ember_film() {
  feta video examples/video/ember-studio.json \
    --storyboard examples/video/ember-action.json \
    --motion examples/video/ember-motion.json \
    --realism cinematic --style luxury \
    --finish 'Vermilion shell=leather' --finish 'Rubber grip=rubber' \
    --finish 'Satin top plate=satin' --finish 'Lens glass=optical' \
    --protect 'Bezel indices' "$@"
}
ember_film --callouts examples/video/ember-callouts.json --editor out/ember.html
```

Open `out/ember.html` in a modern browser. The file includes the unlabelled frames, a part ID image for each frame, the names of all parts, the storyboard, the font and any supplied cues. Check these contents before sharing it. Omit `--callouts` to start with no labels.

For a smaller file, add `--range 12:21` or `--frame 13`. These previews keep the original frame numbers and the entire cue sheet. You can change labels outside the preview, but you can only see the frames you exported. A new label can span the entire current shot.

## Add a label to the grip

1. Pause at frame 13 using the slider or the left and right arrow keys. The camera’s lens is extended.
2. Click the black rubber grip on the front of the red body. You can also choose **New label** and select **Rubber grip** from the list. Hovering highlights the surface under your pointer.
3. Set **Title** to “Hand grip” and **Detail** to “Textured rubber”. Drag the card to the lower left or choose **Bottom left**. Drag the ends of the timeline bar to trim the interval. Drag the middle to shift it.
4. For exact timing, enter **Start** 10, **End** 17 and **Fade** 1. The label appears on frames 10 through 16. The cut to the lens is on frame 17. Toggle **Labels** to compare the clean image and the preview.
5. Choose **Export JSON** and save the downloaded file as `out/callouts.json`. The original HTML stays unchanged. Use **Open plan** to load a saved version. Undo and redo affect this tab only. Export before closing or reloading.

Click an existing card, part or timeline row to edit it. Labels with conflicting positions or overlapping times on the same part block export until corrected. Choose a different position for **Pin covered**. **Out of view** means no visible surface was found. **Outside interval** means the playhead is outside the cue's time range.

## Render the result

Reuse the same model, camera and motion settings. Only the movie step needs FFmpeg with libx264.

```sh
ember_film --callouts out/callouts.json --frame 13 -o out/grip.png
ember_film --callouts out/callouts.json -o out/labelled.mp4
```

For [agent previews](video-callouts.md#composite-or-automate), pass the parsed JSON object as `video_frame.callouts` with the same scene, motion and storyboard. Review the returned targets. Use [render passes](render-passes.md) for separate clean and transparent images.

## What the editor can show

- The editor selects a named part from the native resolution ID image. A pointer follows a visible pixel of that part and can move across its surface. Model small features as separate parts to label them independently.
- The browser uses the renderer’s glyph widths and placement rules. Text smoothing, shadows, fades and playback speed can differ. Check the final PNG or MP4. Rebuild the preview after changing the geometry, animation, framing or lighting.
- Each file has a 64 MiB limit and can include up to 3,600 frames and 256 million pixels in total. Each dimension must be at least 240 pixels. Use shorter ranges for complex scenes. Use a fresh `.html` destination. Local reference images work with the editor. Generate any online enhancements separately.
- The [cue sheet rules](video-callouts.md#write-a-cue-sheet) cover supported text, fade lengths, precise timing and the six positions.

## Design references

[Google’s model-viewer editor](https://github.com/google/model-viewer/blob/v4.4.0/packages/space-opera/src/components/model_viewer_preview/model_viewer_preview.ts#L169-L194) (v4.4.0, 9 October 2026) shows click-to-place annotations on a model. Feta uses the rendered frame and the [Three.js picking example’s mapping from display coordinates to image pixels](https://github.com/mrdoob/three.js/blob/r187/manual/examples/picking-gpu.html#L246-L253) (r187, 30 October 2026). The ID image stays opaque and separate from the graphics to avoid colour loss from [canvas alpha conversion](https://html.spec.whatwg.org/multipage/canvas.html#premultiplied-alpha-and-the-2d-rendering-context).
