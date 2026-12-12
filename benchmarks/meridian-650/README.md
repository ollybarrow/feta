# Meridian 650 export benchmark

Use this motorcycle to check whether a clean checkout reproduces the reviewed Packed model. The input is the [editable scene](scene.json) from the original Studio project. The repository includes the brief, cameras, measurements and expected SHA-256 digests. It contains no prebuilt motorcycle GLB.

For the motorcycle on the project front page, use the [Heritage 4K replay](heritage/).

## Reproduce the approved export

Use Git, a POSIX shell, Rust 1.88 or newer, and either `sha256sum` or `shasum`. Run the following from a fresh clone.

```sh
sh benchmarks/meridian-650/run.sh
```

The script compiles Feta, runs an ordinary `feta build`, checks the packed file against the 24 measurements, and renders the bike, lettering, gauges and luggage. It also verifies that a full-resolution LOD produces the same file and checks the uncompressed fallback. Outputs go to `out/meridian-650/`. Pass a new directory as the first argument to run again. No login, Blender, external asset files or manual fixes are needed.

| Output | Triangles | Bytes | Viewer requirements |
| --- | ---: | ---: | --- |
| model.glb | 581,366 | 3,243,916 | EXT_meshopt_compression and KHR_mesh_quantization |
| standard.glb | 581,366 | 14,721,320 | Core glTF 2.0 |

Both outputs have 458 named parts. The first digest in [expected.sha256](expected.sha256) is the user-approved Packed GLB and the second is the original Standard GLB. The reference build used Rust 1.88 on macOS arm64. The strict check exits with an error on different bytes. Floating-point differences across targets or compilers can affect this result. Inspect the audit and rendered views before attributing a mismatch to visual quality.

For just the model, run this command from the repo root after compiling.

```sh
target/release/feta build benchmarks/meridian-650/scene.json -o motorcycle.glb
```

Packed uses the full authored geometry, lossless texture repacking and quantized vertex attributes. The approved file differs slightly from Standard. An independent check found seven contact changes of at most 0.049 mm. The original scene includes a loose tachometer cable. Treat the asset as a visual model.

## Turn the touring bike into a scrambler

[Replay the nine recorded edits](scrambler/) to compare two branches, inspect the locked engine and export any of the ten revisions without an agent service.

## Try a new design from the same prompt

This separate experiment uses a signed-in Codex CLI. Give Studio only the [brief](brief.txt) and a new output directory.

```sh
target/release/feta studio "$(cat benchmarks/meridian-650/brief.txt)" --parallel 4 -o out/new-bike
```

A new team creates its own scene and measurements. Review its saved views and its own audit. The expected digests apply only to the supplied scene.
