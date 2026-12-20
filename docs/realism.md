# Product photography and film

Use the same 3D scene to make a still, preview the cuts and render a film. Feta computes surface lighting, shadows and visibility at each camera pose. A reference image can guide the colours. The original mesh, camera path and markings stay in the renderer.

![Ember film frame 155 with coated glass and a textured vermilion body](images/gallery/ember-studio.jpg)

*The final pose of the Ember film uses the cinematic lighting setup below and a local colour reference.*

## Try the Ember camera offline

Build with `cargo build --release --locked`. Only MP4 output needs FFmpeg with libx264. Use fresh output names in an existing directory. The [detailed camera](../examples/video/ember-studio.json) works with the [original five shots](../examples/video/ember.json), including the three macro targets.

```sh
export PATH="$PWD/target/release:$PATH"
mkdir -p out
feta render examples/video/ember-studio.json --realism commercial \
  --finish 'Vermilion shell=leather' --finish 'Lens glass=optical' \
  --4k -o out/cover.png

ember() {
  feta video examples/video/ember-studio.json --storyboard examples/video/ember.json \
    --realism cinematic --style luxury --preserve-geometry \
    --finish 'Vermilion shell=leather' --finish 'Rubber grip=rubber' \
    --finish 'Satin top plate=satin' --finish 'Lens glass=optical' \
    --protect 'Bezel indices' "$@"
}
ember --frame 49 -o out/lens.png
ember --keyframes out/poses
ember -o out/film.mp4
```

The last command makes 156 frames at 24 fps. See [video direction](video.md) for other camera moves, aspect ratios, timing and resolution. Use a scene, snapshot or self-contained GLB. The still command uses a single three-quarter pose and accepts `--focus`, `--size`, `--4k` and `--background studio|#RRGGBB`. Use the [standard render options](rendering.md) separately for transparency, HDR environments or path tracing.

## Choose the surfaces

| Option | Effect |
| --- | --- |
| `--realism commercial` | Studio lights, a contact shadow on the studio backdrop and crisp detail throughout the shot. The default when any realism option is present. |
| `--realism cinematic` | A darker backdrop and cooler light. In shots with a named focus, depth from the target centre controls a soft blur of opaque surfaces. |
| `--style luxury` | Warmer highlights and a neutral studio glow. |
| `--finish 'PART=leather'` | Model-space grain and creases. Use `rubber` for a fine grip texture or `satin` for directional brushing. Check the model scale in metres when importing GLBs. |
| `--finish 'PART=optical'` | Simulated coating and softbox reflections for a round lens facing +Z. Use a curved surface so highlights travel across it. |
| `--protect 'PART'` | Retain the original shading on a named part, such as a printed badge. Unlit surfaces are also protected. |
| `--preserve-geometry` | Makes the geometry guarantee explicit. All modes render the source triangles and retain their coverage. |

Repeat `--finish` and `--protect` for different parts. Use exact, unique mesh names and keep any lettering you need to protect separate from the body. Assignments apply to this invocation only. A plan stores the camera moves. Supply the look again for rendering.

## Match an approved still

`--keyframes NEW_DIR` writes the first and last pose of each shot as PNGs up to 768 pixels on the long side, plus a manifest listing frame indices, the storyboard and surface choices. A one-frame shot produces one image. Check composition and use your preferred editor to adjust lighting and finishes. Preserve the crop, background and product layout. Save a matching opaque PNG.

```sh
# After saving the edited final pose as approved.png
ember --reference 155=approved.png --frame 155 -o out/matched.png
ember --reference 155=approved.png -o out/matched.mp4
```

`--reference FILE` uses frame zero. Use zero-based `INDEX=FILE` for other frames. Supply up to 32 distinct keys. One key sets the grade throughout the film. Between keys, Feta blends colour corrections smoothly and holds the closest grade beyond the ends.

Feta checks the aspect ratio (within 3%), samples the visible model and checks agreement with the reference after small adjustments to sampling scale. Mismatched references can fail. The result includes alignment, inlier count and mean absolute RGB error before and after fitting. Feta learns a bounded colour correction of up to 48 levels per 8-bit channel. Generated shapes, text and textures are never pasted onto the model. Inspect close-ups for small differences the alignment test can miss.

## Optional Nano Banana 3 request

Only `--enhance nano-banana-3` contacts Google for an image edit. This requires Python 3 on PATH, a `GEMINI_API_KEY` in the environment and model access. It may incur charges. Each invocation sends one rendered PNG and a fixed prompt to the [Google Gemini Interactions API](https://ai.google.dev/gemini-api/docs/image-generation). The scene file stays local. Protected parts remain visible in the uploaded image. Feta requests a 1K PNG with `store: false` and does not retry. See [Google's model documentation](https://ai.google.dev/gemini-api/docs/models/gemini-nano-banana-3) for availability and aspect ratios.

```sh
ember --frame 155 --enhance nano-banana-3 --save-reference out/google.png -o out/proof.png
# After inspecting the proof, reuse the same reference locally
ember --reference 155=out/google.png -o out/graded.mp4
```

The request uses `--keyframe INDEX`, otherwise the requested `--frame`, otherwise frame zero. `--save-reference` writes the raw response to a separate new file before the alignment test, so a rejected edit can still be reviewed. A failed request or mismatch stops the render. Plans, keyframe export, local references and agent previews run without a Gemini request.

## Check the film

For MP4s, `realism.audit` reports within-shot frame pairs, triplets and warnings about flicker, exposure jumps or colour drift. These are sampled checks before compression. Review any flagged frame in context. Camera motion can legitimately change the colours in view.

For [agent previews](agent-interfaces.md), pass `realism`, `style`, `finishes` and `protect` to `video_frame` alongside `storyboard` and `frame`. For example, use `"finishes":{"Lens glass":"optical"}` and `"protect":["Bezel indices"]`. References, network requests and encoding are CLI operations.
