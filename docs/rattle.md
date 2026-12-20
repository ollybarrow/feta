# Compare mesh bounds and camera cuts with Rattle

`feta kernel` measures the axis-aligned bounds of each indexed triangle mesh. It reports which boxes are separate, just touch, or share positive volume. Supply a storyboard to check which shot owns each frame. For an independent comparison, Feta can run a local [Anthropic Rattle](https://github.com/anthropics/rattle) executable on the same numbers.

**Research status.** The normal Feta build uses Rust alone. The Rattle code is an opt-in experiment. Its contracts require a successful Rattle proof run before making any verification claim. Anthropic describes its toolchain as an unmaintained research preview with [known limitations](https://github.com/anthropics/rattle/blob/main/rattle/docs/THREAT_MODEL.md). Use trusted inputs and binaries in an isolated development environment.

## Try the Rust command

From a checkout with Rust 1.88 or newer, run the following commands.

```sh
cargo build --locked
target/debug/feta kernel examples/video/ember-studio.json \
  --storyboard examples/video/ember.json
```

The [Ember camera](../examples/video/ember-studio.json) has 152 parts and 84,160 triangles. The command checks 11,476 box pairs. Its [five shots](../examples/video/ember.json) span 156 frames. Without `--compare`, the report says `comparison.status = "not_requested"`.

- `boundsMetres` contains the per-part minimum and maximum XYZ positions in metres, using vertices referenced by triangles. A flat mesh has zero thickness along at least one axis if it lies in a coordinate plane.
- `boxPairs` counts all pairs and names up to 32 touching or overlapping candidates in input order. Two boxes touch if their intersection is nonempty with zero volume. No tolerance is applied. Use [mesh clearance checks](motion.md) to investigate actual surface contact.
- `timeline` counts shots and frames. A cut belongs to the next shot. The request tests shot selection only. It does not animate joints or validate camera focus against the model.

Inputs can be a scene, a snapshot or a self-contained static GLB accepted by [mechanical import](mechanics.md). Feta compares each model in its own coordinate representation. Packed GLB quantization can change an exact contact relative to the source. The experiment accepts up to 512 parts, 1,000,000 vertices and 2,000,000 triangles, with [normal storyboard limits](video.md).

## Build and test the Rattle worker

The [upstream build instructions](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/README.md#building-from-source) require x86-64 Linux with AVX2, Rustup, GCC and Bazelisk installed as `bazel`. Plan for 32 GiB of memory during bootstrap and at least 10 GB of free disk. The upstream estimate is four to six hours on 12 cores. Keep the Rattle checkout beside the Feta checkout. Use a fresh destination.

```sh
git clone https://github.com/anthropics/rattle.git ../rattle
git -C ../rattle checkout --detach 3237c1496bb7566637d2bacf51c67d8c984d4e56
(cd ../rattle/antt && rustup target add x86_64-unknown-linux-musl)
(cd ../rattle/rattle && ./bootstrap.sh)
sh scripts/check-rattle.sh
```

The [check script](../scripts/check-rattle.sh) builds both Bazel targets with proofs enabled, then runs the CLI tests against that executable. The upstream [checked setting](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/bazel/checked.bzl) is set to `off` to recheck library proofs locally. A missing compiler or failed proof stops the script.

```sh
target/debug/feta kernel examples/video/ember-studio.json \
  --storyboard examples/video/ember.json \
  --compare rattle/bazel-bin/runner/feta_kernel
```

Only an explicit CLI argument can select a program. Feta runs it directly with a cleared environment and a 30-second deadline. The worker has the user's file permissions. Never pass an executable from an untrusted project. Feta requires a successful exit and an exact binary match. A discrepancy, missing executable or timeout fails the command. A match reports `comparison.status = "matched"` and the number of bytes compared. This checks the selected program's behavior on that input. It cannot establish how the program was built.

## What each check covers

1. [Native Rattle functions](../rattle/geometry/src/lib.rt) declare totality and postconditions for integer minima, maxima, interval intersections, triangle index bounds and half-open frame membership. The [AnTT tactic](../rattle/geometry/proofs/Lib.antt) asks the prover to discharge those obligations. The runner uses Rattle's [Rust dialect](https://github.com/anthropics/rattle/tree/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/tests/dialect). The contracts do not cover the full scene loader, all of the runner's behavior or the renderer.
2. `cargo test --locked --test kernel` works without Bazel. The [test harness](../tests/kernel/worker.rs) removes the five annotations and postconditions in a temporary copy and compiles the bodies with Rust. It exercises every relative ordering of up to four operands, then checks both Ember cuts, Packed and Standard GLBs, malformed packets and comparison failures. This is a behavioral test. Only the separate check script also requires a real Rattle build.
3. Optionally run `z3 rattle/checks/order.smt2`. The [independent model](../rattle/checks/order.smt2) searches for binary32 counterexamples to finite-value detection, ordering and equality. The expected output is three `unsat` results. This checks the mathematical model of the key conversion independently of either compiler.

## Replay a packet

```sh
mkdir -p out
target/debug/feta kernel examples/video/ember-studio.json \
  --storyboard examples/video/ember.json --request out/ember.fk
rattle/bazel-bin/runner/feta_kernel < out/ember.fk > out/ember-result.bin
```

The optional request file must be new. With `--compare`, Feta publishes it only after a match. Treat it as model data. It contains the actual coordinates and connectivity, omitting all filenames, labels, materials and camera angles.

| Block | Wire format |
| --- | --- |
| Request header | Four ASCII bytes `FK01`, then part count |
| Each part | Vertex and triangle counts, XYZ binary32 triples, then triangle triples of zero-based vertex indices |
| Timeline | Shot count and frame count for each shot, or a zero count for no storyboard |
| Reply header and bounds | `FR01`, then minimum XYZ and maximum XYZ as six ordered integer keys per part |
| Pair classes | One byte per pair in increasing order of first index then second index, with first less than second. Separate is 0, touching is 1 and overlapping is 2. |
| Timeline reply | For each frame, one byte for the zero-based shot index and a 32-bit local frame index |

All multibyte fields are little endian. Integers use unsigned 32-bit words unless noted. [Coordinate keys](../rattle/runner/src/bounds.rs) map either zero to 0x80000000, complement every bit of a strictly negative input and set the high bit on positive inputs. Non-finite coordinates are rejected.
