# Meridian 650 · Heritage

![No. 73 in racing green, with a leather saddle, copper spokes and high exhausts, rendered by Feta on the CPU](../../../docs/images/heritage.png)

The image above is a smaller studio render. The recipe below produces a 16:9 shot at 3840 × 2160. Both use the [same camera direction](camera.json) and [amber and ice environment](amber-ice.hdr).

## Build from source

Run this from the repository root with Rust 1.88 or newer. Cargo downloads dependencies on the first build. The model and lighting inputs are in this repository.

```sh
cargo run --release --locked --example heritage
```

The [example](../../../examples/heritage.rs) takes the [touring scene](../scene.json) through the [nine scrambler edits](../scrambler/edits/). It uses named selections to apply the [Heritage palette](palette.json), preserving the tyre artwork. It exports a Packed GLB, runs [37 measurements](../scrambler/measurements.json) on that file and renders the checked geometry. The replay uses no model service. For another run, append `-- out/heritage-2` or another unused path.

| File under `out/heritage/` | Reference output |
| --- | --- |
| `scene.json` | 509 editable parts |
| `model.glb` | 539,742 triangles and 4,535,244 bytes |
| `audit.json` | All 37 checks pass, including wheelbase, tyre footprints and spoke counts |
| `heritage.png` | CPU render at 3840 × 2160, 32 samples per pixel and two bounces |

Compare the two binary outputs against the [reference hashes](expected.sha256) from Rust 1.88 on macOS arm64. Other compilers or platforms can produce differences in floating-point calculations. Inspect the render and measurements if the bytes differ.

```sh
(cd out/heritage && shasum -a 256 -c ../../benchmarks/meridian-650/heritage/expected.sha256)
```

On Linux you can substitute `sha256sum -c` for `shasum -a 256 -c`.

## Change the shot

The [CLI](../../../docs/rendering.md) can reproduce the same frame from the GLB. Try turning the light by changing `--rotate`, or swap the panorama for another Radiance HDR file.

```sh
cargo build --release --locked
inputs=benchmarks/meridian-650/heritage
target/release/feta render out/heritage/model.glb --studio --photoreal --4k \
  --camera "$inputs/camera.json" --fov 29 --hdri "$inputs/amber-ice.hdr" \
  --rotate 120 -o out/heritage/repeat.png
```

## Pull it apart

The [exploded view](explode.json) uses 21 sliders. The frame stays in place as the assemblies separate. The loop check verifies the return to the original pose. The movement is for illustration and does not model a physical disassembly sequence.

```sh
target/release/feta animate out/heritage/scene.json \
  benchmarks/meridian-650/heritage/explode.json -o out/exploded
target/release/feta pose out/exploded/model.glb --time 2.5 -o out/open.glb
```

Play `out/exploded/model.glb` in a meshopt-capable animation viewer or inspect `out/open.glb` at maximum separation. To produce the README animation as well, use a [supported GPU](../../../docs/gpu.md), a POSIX shell and FFmpeg. The [gallery script](gallery.sh) moves the camera, renders the frames with Feta and encodes `out/frames/heritage.gif`.

```sh
cargo build --release --locked --features gpu
sh benchmarks/meridian-650/heritage/gallery.sh
```
