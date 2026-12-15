# GPU previews and live orbit

Build the desktop renderer once. The default CPU build stays independent of the
graphics and window libraries. The GPU build includes both renderers.

```sh
cargo build --release --locked --features gpu
target/release/feta build examples/cart.json -o cart.glb
target/release/feta render cart.glb --gpu --size 1280x720 -o preview.png
target/release/feta render cart.glb --gpu --transparent -o cutout.png
target/release/feta render cart.glb --interactive
```

Drag with the left mouse button to orbit, use the wheel or trackpad to zoom,
and press Escape to close the window. The live viewer keeps geometry, textures,
lighting and shadow data on the device across frames and redraws on demand.
Use `--gpu` for a single PNG without opening a window. The JSON report includes
the renderer, dimensions, file size and elapsed time.

For a single GPU frame, use `--transparent` for a straight-alpha PNG or
`--background '#151F34'` for a flat sRGB background. Both remove the floor
while preserving the environment lighting and reflections. The interactive
window keeps the standard backdrop. See [background options](rendering.md#transparent-and-solid-backgrounds)
for CPU rendering with a separate ground shadow.

The optional renderer uses wgpu with Metal on macOS, Vulkan on Linux, and
Direct3D 12 or Vulkan on Windows. A compatible adapter and driver are required.
A system software adapter can also be selected by wgpu. The live viewer
requires a desktop session. Run `feta render --help` to check whether a given
binary has GPU support compiled in.

## Match the shot

The GPU and CPU studio renderers share the GLB decoder, material inputs,
orthographic cameras, environment lighting, exposure in EV stops, Khronos PBR
Neutral tone mapping and sRGB output. Both accept a Radiance latitude-longitude
environment. Try the same camera and lighting for the preview and final PNG.

```sh
target/release/feta render cart.glb --gpu --view hero --4k --exposure 0.25 -o large.png
target/release/feta render cart.glb --gpu --hdri workshop.hdr --rotate 45 -o study.png
target/release/feta render cart.glb --studio --photoreal --hdri workshop.hdr --rotate 45 -o final.png
```

The GPU uses four-sample rasterization, a filtered shadow map and image-based
reflections. The preview caps panoramas at 4096 pixels per side and stores
lighting in half precision. Transparent batches are sorted by their centres.
Intersecting panes, cutout shadows and fine texture minification can differ
from the CPU render. Use the CPU path for perspective, ray-traced reflections,
secondary light bounces and adjustable sampling.

## Verify the adapter

```sh
cargo test --locked --features gpu --test gpu
FETA_GPU_BENCHMARK=cart.glb cargo test --locked --release --features gpu --lib orbit_throughput -- --ignored --nocapture
```

The integration test exercises an odd-width PNG and HDR environment, clearcoat
and exposure. Its render check skips hosts without a compatible adapter. The
optional benchmark requires an adapter. It times 120 offscreen camera poses
after upload and warm-up, excluding presentation, PNG encoding and readback.
