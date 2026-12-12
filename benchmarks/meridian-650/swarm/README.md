# Meridian 650 · Swarm Replay

Four modeling agents built this touring motorcycle from the [original brief](../brief.txt). Feta then reviewed the assembled model and accepted the second round after repairs. This folder contains the final editable scene, the four component scenes, the team plan and the measurement evidence.

| Modeler | Contribution | Named parts |
| --- | --- | ---: |
| [Core](source/components/core/scene.json) | Frame, tank and saddle | 124 |
| [Running](source/components/running/scene.json) | Wheels, suspension and forks | 135 |
| [Power](source/components/power/scene.json) | Boxer engine and exhausts | 121 |
| [Touring](source/components/touring/scene.json) | Panniers, headlamp, instruments and controls | 118 |
| Final repair | Additional parts without a component owner | 9 |

## Watch the assembly

Run from the repository root with Rust 1.88 or newer and a [supported desktop GPU](../../../docs/gpu.md). Playback is local and starts no agents.

```sh
cargo build --release --locked --features live
target/release/feta live benchmarks/meridian-650/swarm --swarm
```

The [team plan](source/team.json) and part names determine ownership. Several cursors may show an individual modeler's work. Gray marks additions from the final repair. The order and pointer motion are animated for the replay. The [live view guide](../../../docs/live.md#watch-a-swarm-replay) covers controls and MP4 export.

## Export and check the motorcycle

The [final scene](source/scene.json) contains all 507 parts. It includes repairs to the combined model, so use it for export. The default CPU build works without a display.

```sh
cargo build --release --locked
mkdir -p out
bike=benchmarks/meridian-650/swarm
target/release/feta build "$bike/source/scene.json" -o out/meridian.glb
target/release/feta audit out/meridian.glb "$bike/measurements.json"
```

The reference export has 546,012 triangles. All 24 [measurement checks](measurements.json) passed in the [saved audit](audit.json). They check the visual model against its design targets. The [export benchmark](../) and [Heritage scrambler](../heritage/) use different revisions.
