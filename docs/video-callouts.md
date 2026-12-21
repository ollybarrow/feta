# Label moving parts in a film

A callout links text to a named part. The card stays in its chosen screen position while its pointer follows the visible surface. If the part disappears behind a cover, the label disappears too. Use this for a product walkthrough, an assembly sequence or a labelled still.

![An exploded Ember lens with a pointer on the focus ring](images/gallery/ember-callouts.png)

[Open a visual editor](video-editor.md) to pick parts and adjust labels on the film. You can also write the JSON directly.

## Film the Ember camera

The [cue sheet](../examples/video/ember-callouts.json) follows four parts of the [Ember model](../examples/video/ember-studio.json) through the [four shots](../examples/video/ember-action.json). Travel and rotation describe the [demonstration rig](../examples/video/ember-motion.json). Feta draws your text verbatim, so verify any dimensions or product claims before publishing.

Build with `cargo build --release --locked`. From the repository root, choose new output names. Only the movie command requires FFmpeg with libx264.

```sh
export PATH="$PWD/target/release:$PATH"
mkdir -p out
ember_labels() {
  feta video examples/video/ember-studio.json \
    --storyboard examples/video/ember-action.json \
    --motion examples/video/ember-motion.json \
    --realism cinematic --style luxury \
    --finish 'Vermilion shell=leather' --finish 'Rubber grip=rubber' \
    --finish 'Satin top plate=satin' --finish 'Lens glass=optical' \
    --protect 'Bezel indices' --callouts examples/video/ember-callouts.json "$@"
}
ember_labels --frame 13 -o out/focus.png
ember_labels --passes out/labels --range 12:21
ember_labels -o out/ember.mp4
```

Open `out/labels/index.html` to scrub across the cut from the focus ring to the front element. Switch between **Beauty**, **Clean** and **Overlay**. The checkerboard shows transparent areas. If local file access is restricted, [serve the export on localhost](render-passes.md#try-it-on-ember).

## Write a cue sheet

Save this as `out/lens.json` for a single still.

```json
{
  "accent": "#ED4218",
  "cues": [
    {
      "part": "Lens glass",
      "text": "Front element",
      "slot": "topLeft",
      "start": 0,
      "end": 1
    }
  ]
}
```

```sh
feta render examples/video/ember-studio.json --callouts out/lens.json \
  --realism commercial --size 960x540 -o out/lens.png
```

- Use a [film preset or storyboard](video.md) with a scene, snapshot or GLB. The same cue sheet works with [motion plans or GLB playback](animated-films.md). For stills, use the single interval `[0,1)`.
- `start` is inclusive and `end` is exclusive. Count frames from zero across the whole film, including cuts. A range export keeps those numbers. Set optional `fade` to the number of frames to fade at each end, up to half the cue duration. For example, `fade: 2` gives one-third and two-thirds opacity at the start and the reverse at the end. The default is zero.
- Choose `topLeft`, `middleLeft`, `bottomLeft`, `topRight`, `middleRight` or `bottomRight`. Overlapping cues must use different slots and different parts. Use exact, unique part names. The plan accepts 1–128 cues and the CLI file limit is 256 KiB.
- Give each cue a `text` line and an optional `detail` line, each up to 64 characters. Feta checks the measured width against the output size. Both image dimensions must be at least 240 pixels. Use short, left-to-right text supported by the embedded Ubuntu Light font. Complex script shaping and bidirectional layout are unavailable. The optional plan-wide `accent` is an sRGB hex colour and defaults to `#FF5829`.
- Generate `--plan` and reference `--keyframes` separately. Feta adds labels after lighting and colour matching. Reference learning and any requested image enhancement use unlabelled geometry.

## Check the pointers

The proof result and each manifest frame include a `callouts` array of active cues. Each reports the part, text, slot, visible pixel count, card `box` as `[x,y,width,height]`, opacity and a zero-based `target` pixel measured from the top left.

| Status | What to check |
| --- | --- |
| `visible` | The target belongs to the named part in the part ID image. Look for leaders crossing other labels or details. |
| `hidden` | There are no eligible pixels. Check the angle, crop and objects in front of the part. |
| `covered` | The cards would obstruct a pointer. Move a cue to a different slot or stagger the labels. |

Hidden and covered cues have a null target and zero opacity. Feta chooses the largest set of cards that leaves space for their pins, preferring earlier entries on ties. The pointer seeks a visible pixel near the silhouette centre with a bias toward the card. It may shift across a hole or to a different face as the part rotates. For a specific feature such as a screw head, model it as a separate named part. The renderer does not solve leader crossings.

## Composite or automate

With `--passes`, each [frame folder](render-passes.md#read-the-files) gains `clean.png` and `overlay.png`. Composite the straight-alpha overlay over the clean plate in linear light to reproduce `beauty.png`. Depth, normals, part IDs and masks stay free of text. The manifest stores the cue sheet under `callouts`.

With Ember loaded, try the following [JSON Lines](agent-interfaces.md) request or pass its `args` to MCP’s `video_frame`. Reuse the same inline motion and storyboard for each layer.

```json
{"op":"video_frame","args":{"frame":0,"storyboard":{"fps":15,"size":[640,360],"shots":[{"frames":1,"from":[-29,12,1],"to":[-29,12,1]}]},"callouts":{"cues":[{"part":"Lens glass","text":"Optics","slot":"topRight","start":0,"end":1}]},"pass":"overlay"}}
```

Read `passInfo.callouts` with a pass, or `callouts` on a plain proof. Both `clean` and `overlay` require a cue sheet. Without one, the existing five passes and ordinary frame responses stay unchanged.

## Design references

- [Model Viewer’s animated hotspots](https://github.com/google/model-viewer/blob/v4.4.0/packages/modelviewer.dev/examples/annotations/index.html#L151-L164) (v4.4.0, October 2026) illustrate pointers that follow moving surfaces. Feta uses the visible pixels of each named mesh, which lets it hide a fully occluded label.
- Frame intervals follow the [OpenTimelineIO TimeRange convention](https://github.com/AcademySoftwareFoundation/OpenTimelineIO/blob/v0.18.1/src/opentime/timeRange.h#L27-L29) (v0.18.1, November 2025).
- [PNG Third Edition](https://www.w3.org/TR/2025/REC-png-3-20250624/#6AlphaRepresentation) (June 2025) defines straight alpha and describes [linear-light compositing](https://www.w3.org/TR/2025/REC-png-3-20250624/#13Alpha-channel-processing).
