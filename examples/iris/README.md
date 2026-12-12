# Fourteen-blade iris

![A knurled blue dial turns to open and close fourteen copper and brass leaves.](../../docs/images/gallery/iris.gif)

The [scene](scene.json) gives each leaf its own pivot. In the [motion plan](plan.json), a single ring turns 24° and drives the leaves through 48° in the opposite direction. Try changing its keyframes or the drive ratio.

From the repository root, run these commands with a fresh output directory.

```sh
cargo build --release --locked
mkdir -p out
target/release/feta animate examples/iris/scene.json examples/iris/plan.json -o out/iris
target/release/feta pose out/iris/model.glb --time 0.6 -o out/iris/half.glb
target/release/feta render out/iris/half.glb --studio --camera examples/iris/camera.json \
  --size 864x540 --rotate 33 -o out/iris/half.png
```

Open the animated `out/iris/model.glb` in a meshopt-capable viewer. Inspect `out/iris/report.json` for the travel and loop checks. This illustrative rig does not test blade clearances.

## Render the GIF

With a [compatible GPU](../../docs/gpu.md), a POSIX shell and FFmpeg, the [reproduction script](reproduce.sh) samples 60 frames at 25 fps. Run it from the example folder with a new output directory.

```sh
cargo build --release --locked --features gpu
(cd examples/iris && FETA=../../target/release/feta sh reproduce.sh ../../out/iris-gif)
```

Open `out/iris-gif/iris.gif` to see the complete 2.4-second cycle.
