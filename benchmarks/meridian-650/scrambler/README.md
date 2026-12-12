# Meridian 650 · Mojave No. 73

Replay the nine [edit batches](edits/) an agent made for the [desert scrambler brief](brief.txt). Feta starts with the [touring scene](../scene.json) on `main` at revision 1. It applies the edits in order on `scrambler`, lifting the chassis by 74 mm, locking the boxer engine and fitting knobby tyres and high pipes.

![The green touring bike and its raised Mojave No. 73 scrambler variant](../../../docs/images/meridian.jpg)

[Apply the Heritage finishes and render the scrambler in 4K](../heritage/).

## Replay offline

Use a POSIX shell, Rust 1.88 or newer and either `sha256sum` or `shasum`. If the Rust dependencies are missing, run `cargo fetch --locked` once while online. Run the replay from the repository root.

```sh
sh benchmarks/meridian-650/scrambler/run.sh
```

Open `out/meridian-650-scrambler/views/board.png` for the full bike and `views/focal.png` for close-ups. To replay again, pass a fresh directory such as `out/mojave-2`. No agent service or prebuilt GLB is needed.

The script checks `original.glb` against the [touring Packed digest](../expected.sha256) and `model.glb` against the [revision 10 digest](expected.sha256). The reference scrambler has 509 parts, 539,742 triangles and 3,190,640 bytes. Different targets or compilers can produce different bytes from Rust 1.88 on macOS arm64, which fails the strict check. Review the views and `audit.json` for the agent's [37 measurements](measurements.json). These checks cover a visual model.

## Inspect or continue the design

```sh
bike=out/meridian-650-scrambler/bike
target/release/feta log "$bike" scrambler
target/release/feta show "$bike" scrambler '@boxer'
target/release/feta export "$bike" 6 -o out/high-pipes.glb
target/release/feta branch "$bike" next --from scrambler
```

Use `"base":10` for the first [edit](../../../docs/model-history.md) on `next`. Keep `bike/` for groups, locks and revision history. The standalone `scene.json` contains the final geometry and materials. See `history.json` for revision messages and `diff.json` for changes from the touring bike.
