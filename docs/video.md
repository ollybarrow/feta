# Direct a product film

Use `feta video` to film an editable scene, a model snapshot or a self-contained GLB on the CPU. The camera moves through a sequence of shots. Feta renders the geometry, lighting, shadows and visibility again at every camera pose. The model stays fixed by default. For [animated product films](animated-films.md), add `--motion PLAN.json` or use `--play` on a Feta clip. MP4 output is silent.

Use the [3D shot director](video-director.md) with `--director NEW.html` to orbit a model, change camera moves and export a storyboard.

For [visual editing](video-editor.md), use `--editor NEW.html` to pick parts, place labels and export the cue sheet in a browser.

Use [tracked callouts](video-callouts.md) to label visible parts in a proof or movie. Add `--callouts FILE.json` to the same camera and motion plans.

To isolate a moving part or guide an external video editor, [export render passes](render-passes.md) with `--passes NEW_DIR`. Scrub all five layers in the included viewer.

For softbox reflections, textured finishes, depth of field and keyframe colour matching, follow the [realism guide](realism.md).

## Make a first cut

Build the default CLI with `cargo build --release --locked`. For MP4 export, put [FFmpeg with libx264](https://ffmpeg.org/ffmpeg-codecs.html#libx264_002c-libx264rgb) on PATH. Planning and PNG previews work without FFmpeg, a display or a GPU. Choose new filenames in an existing directory.

```sh
export PATH="$PWD/target/release:$PATH"
mkdir -p out
feta video examples/video/camera.json --preset showcase --plan -o out/cuts.json
feta video examples/video/camera.json --storyboard out/cuts.json --frame 48 -o out/detail.png
feta video examples/video/camera.json --storyboard out/cuts.json -o out/camera.mp4
```

The first command prints an editable storyboard and saves a copy. The default is six seconds at 24 fps and 1280 × 720. Frame indices start at zero. Frame 48 starts the second shot of the default showcase. Check the first and last frames of each shot before encoding a large film.

## Choose a camera move

| Preset | Motion |
| --- | --- |
| `showcase` | Three shots with an opening arc, a tighter high angle and a wider final view. |
| `orbit` | One continuous 360° turn. The first pose occurs only once so the loop plays smoothly. |
| `push` | Move from an establishing view into a tighter crop with a small change of angle. |

```sh
feta video examples/video/camera.json --preset orbit --seconds 10 --fps 30 --size 1080x1920 -o out/vertical.mp4
feta video examples/video/camera.json --preset push --focus "Lens glass" --background '#F1E8D6' --4k --frame 0 -o out/lens.png
```

Use `--seconds` and `--fps` with a preset. Feta rounds the total to the nearest whole frame. The showcase needs at least three frames. For a custom storyboard, edit `fps` and each shot's `frames` directly. The `--focus`, `--background` and `--size` overrides apply across all shots, including custom ones.

## Edit shots by name

The [Ember 35 example](../examples/video/ember.json) cuts from a wide shot to the lens, shutter and exposure dial of the [camera model](../examples/video/camera.json). Its five shots last 156 frames, or 6.5 seconds at 24 fps. The [three-second vertical cut](../examples/video/vertical.json) opens on the lens and uses different framing and timing for a phone screen.

```sh
feta video examples/video/camera.json --storyboard examples/video/ember.json -o out/ember.mp4
feta video examples/video/camera.json --storyboard examples/video/vertical.json -o out/teaser.mp4
```

A minimal editable shot looks like this.

```json
{
  "size": [1280, 720],
  "fps": 24,
  "shots": [
    {
      "frames": 48,
      "focus": "Lens glass",
      "from": [-22, 7, 0.73],
      "to": [9, 3, 1.04],
      "anchor": [0.58, 0.5],
      "easing": "smooth",
      "background": "studio"
    }
  ]
}
```

- `from` and `to` are [yaw in degrees, pitch in degrees, zoom]. Yaw starts at +Z and turns towards +X. Positive pitch looks down from above. Use ±3600° yaw, ±89.9° pitch and zoom from 0.1 to 20.
- `focus` selects one exact, unique mesh name. Omit it for the whole model. Other parts remain visible and may obscure the target. The orthographic camera fits the target's bounding box across the shot at zoom 1. Higher zoom deliberately crops the view.
- `anchor` pins the target's centre at normalized screen coordinates measured from the upper left. Both coordinates default to 0.5. Move the target to leave space for titles during editing.
- `smooth` eases into and out of a move. `linear` keeps a constant pace. A one-frame shot uses its first pose. A linear whole turn with unchanged pitch and zoom omits the repeated end pose. Shots join with hard cuts.
- `studio` gives a shaded backdrop. Use an opaque `#RRGGBB` for a solid background. Inspect transparency and materials on the actual output.
- Supply 1–128 shots, 1–60 fps and up to ten minutes total. Dimensions must be even, 64–4096 pixels per side with at most 8,847,360 pixels per frame. `--4k` sets 3840 × 2160. Use `--size 2160x3840` for portrait UHD. Storyboard files are limited to 256 KiB.

## Direct from an agent

Try `feta tools "make a sizzle reel"` or `feta tools "preview a shot"` to find the relevant operations.

1. Load the scene into [MCP or JSON Lines](agent-interfaces.md) and call `plan_video` with `{"preset":"orbit","seconds":4,"fps":24,"size":[640,360]}`. The result contains `storyboard`, total `frames` and the session `revision`.
2. Pass that storyboard object and `frame` to `video_frame`. Include `ifRevision` with the returned revision. MCP gives an image plus metadata. JSON Lines includes `pngBase64`. Both tools are read-only.
3. Save only the `storyboard` object to JSON. Export the scene at the same revision. Use the CLI with `--storyboard` to encode the final film. Increase resolution with `--size` while keeping the same aspect ratio to preserve the framing.

Feta streams [raw RGBA frames](https://ffmpeg.org/ffmpeg-formats.html#rawvideo) to FFmpeg. It publishes the [MP4](https://ffmpeg.org/ffmpeg-formats.html#MOV_002fMPEG_002d4_002fISOMBFF-muxers) after encoding succeeds. The CLI reports the path, size, bytes, frame count, frame rate, shot count and duration.

Run `cargo test --locked --test video --test video_agents` for the CLI and agent tests. With FFmpeg and ffprobe installed, add `-- --include-ignored` to decode and count the exported frames too.
