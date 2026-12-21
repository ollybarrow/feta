# Composite a product film

To change the finish on a moving lens, use its mask to limit the edit, depth to preserve the shape and the colour frame to check the result. Feta exports five PNGs from the same pose at every frame, along with the camera and a part legend. Everything runs locally on the CPU.

![Ember’s lens at frame 8 in the offline viewer, with thumbnails for colour, depth, normals, part IDs and the lens mask](images/gallery/ember-passes.png)

With [tracked callouts](video-callouts.md), the viewer also shows the clean frame and transparent graphics. Labels appear on the beauty image. The four data layers still describe the geometry.

## Try it on Ember

Build with `cargo build --release --locked` and run from the repository root. This [two-shot storyboard](../examples/video/ember-passes.json) films the [Ember camera](../examples/video/ember-studio.json) with its [joint motion](../examples/video/ember-motion.json). The first shot shows the mechanism extending. Frame 11 cuts to a close-up that tracks the glass as it returns.

```sh
export PATH="$PWD/target/release:$PATH"
mkdir -p out
feta video examples/video/ember-studio.json \
  --storyboard examples/video/ember-passes.json \
  --motion examples/video/ember-motion.json \
  --realism commercial --style luxury \
  --finish 'Vermilion shell=leather' --finish 'Lens glass=optical' \
  --finish 'Satin top plate=satin' \
  --mask 'Lens glass' --mask 'Focusing collar' \
  --mask 'Focusing ribs' --mask 'Lens bezel' \
  --passes out/ember
```

Open `out/ember/index.html` with the numbered folders beside it. Play, step or scrub the 21 frames. Switch to **Part IDs** for a colour key and **Mask** to check the selection. Download keeps the original PNG precision. If local files are blocked, run `python3 -m http.server 8000 --bind 127.0.0.1 --directory out/ember` and open `http://127.0.0.1:8000/`.

## Choose what to render

- Supply a fresh directory under an existing parent. Use a scene, snapshot or GLB with a [camera preset or storyboard](video.md). For moving parts use [`--motion PLAN.json` or `--play`](animated-films.md).
- Export the whole timeline, add `--frame 11` for one frame or `--range 8:13` for frames 8 through 12. Frame numbers and time stay relative to the full film. Split large jobs into fresh directories. Each job allows 3,600 frames, 256 million pixels across frames (width × height × count) and 16 MiB of frame records. At `--4k`, use at most 30 frames per job.
- Omit `--mask` to include the entire visible foreground. Repeat it with exact, unique part names to combine their visible areas. A fully hidden selection gives a black mask. Duplicate, unknown and ambiguous names fail.
- [Lighting, finishes and local references](realism.md) affect the colour image. Export online enhancements, keyframes, plans and MP4s separately. Pass export needs neither FFmpeg nor a provider account.

## Read the files

`manifest.json` records the storyboard, frame rate, resolution, look and an array of frames. Each frame carries its original zero-based `frame` and `shot`, `seconds`, optional `motionTimeSeconds`, camera, part list and selection. Read the images under its `dir`, such as `000011/`.

| PNG | Meaning |
| --- | --- |
| `beauty.png` | The same opaque sRGB image as a matching `--frame` proof. |
| `depth.png` | 16-bit grayscale. Zero means background. Larger codes are closer to the camera. |
| `normal.png` | Camera-space shading normals include the model’s normal maps, before procedural finish grain. Decode each RGB byte as `2 * byte / 255 - 1` and normalize the vector. |
| `parts.png` | Match RGB bytes to each entry's `color` in `parts`. One-based IDs follow mesh traversal order and stay stable through motion and cuts. Recheck the legend after editing the scene. |
| `mask.png` | Grayscale 255 for visible selected surfaces and 0 elsewhere. Compare `maskPixels` with `foregroundPixels` to track coverage. |

Treat the last four layers as data. Avoid colour correction and use nearest-neighbour sampling for IDs and masks. Black marks the background. Each pixel samples the nearest eligible surface at its centre. Cutouts use their material threshold and blended surfaces need alpha ≥ 0.5. Thin features, reflections, soft focus and blended edges in the beauty image can differ from this hard selection.

### Reconstruct a point in metres

`depthRange` is the half-span around the camera target plane. It defaults to the longest side of the initial model bounds for every frame. Choose a larger value with `--depth-range 0.25` if needed for an exploded view. Check `clippedPixels` before measuring. Clamped values lose distance information.

For a foreground pixel `(x, y)` counted from the top left of a `w × h` image, use its unsigned 16-bit sample and the frame's orthographic camera. The vectors are in glTF world coordinates.

```text
scale = camera.width / w
z = (sample - 32768) * depthRange / 32767
P = camera.target_gltf
  + camera.right_gltf * (x + 0.5 - w/2) * scale
  + camera.up_gltf * (h/2 - y - 0.5) * scale
  + camera.toward_camera_gltf * z
```

## Request one pass from an agent

In a session with Ember loaded, send this line through [JSON Lines](agent-interfaces.md) or use the `args` object with MCP's `video_frame`. Reuse the storyboard from `plan_video` and the same inline `motion` object for animated calls.

```json
{"op":"video_frame","args":{"frame":0,"pass":"mask","mask":["Lens glass"],"storyboard":{"fps":10,"size":[480,270],"shots":[{"frames":1,"from":[-31,13,1.1],"to":[-31,13,1.1]}]}}}
```

Choose `beauty`, `depth`, `normal`, `parts` or `mask`. Only `mask` accepts a selection and only `depth` accepts `depthRange`. Read `passInfo` next to the image (MCP) or `pngBase64` (JSON Lines). Omit `pass` for the usual frame response.

## Conventions and references

- Camera normals use +X right, +Y up and +Z toward the camera, consistent with the [OpenUSD camera axes](https://github.com/PixarAnimationStudios/OpenUSD/blob/v26.11.1/pxr/usd/usdGeom/camera.h#L60-L62) in [26.11.1, October 2026](https://github.com/PixarAnimationStudios/OpenUSD/blob/v26.11.1/CHANGELOG.md#L3).
- Use a decoder that retains the 16-bit samples specified in [PNG Third Edition, June 2025](https://www.w3.org/TR/2025/REC-png-3-20250624/#7Scanline).
- [VACE, section 3.1](https://arxiv.org/html/2503.07598v2#S3.SS1) describes combining video guidance with masks. Check the receiving model's depth normalization and mask polarity before importing Feta's frames.
