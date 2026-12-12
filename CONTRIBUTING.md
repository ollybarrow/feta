# Contributing to Feta

Use Rust 1.88 or newer with rustfmt and Clippy. Build and test from the repository root. The test suite uses local fixtures for AI workers and does not require a signed-in account.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --release --locked --all-targets
cargo build --release --locked
```

## Find the implementation

| Area | Source |
| --- | --- |
| Scene types and geometry | [model](src/model/) and [session](src/session/) |
| Semantic edits, revisions and merges | [semantic](src/semantic/), [project](src/project/) and [history](src/history/) |
| CLI, MCP and JSON Lines | [main](src/main.rs), [operations](src/operations/) and [protocol](src/protocol/) |
| Agent teams and visual review | [team](src/team/) and [studio](src/studio/) |
| Generation budgets and live controls | [quality](src/studio/quality.rs), [control](src/studio/control.rs) and [live view](src/live/) |
| Rendering and measurements | [preview](src/preview/), [inspect](src/inspect/) and [audit](src/audit/) |
| GLB encoding and optimization | [glb](src/glb/), [optimize](src/optimize/), [simplify](src/simplify/) and [lod](src/lod/) |

## Verify a change

- For a bug, include a small failing scene or command sequence and the expected result. Add a regression test in the relevant module or in [tests](tests/).
- For geometry or export changes, compare [the touring bike](benchmarks/meridian-650/) before and after. Inspect the rendered views as well as the measurement report.
- For model history changes, [replay the scrambler](benchmarks/meridian-650/scrambler/). Check that both the old and new revisions still export correctly.
- For Studio changes, test the default build and run `cargo test --locked --features live --bin feta --test live --test quality --test controls`. On a GPU desktop, check [timeline playback and comparison](docs/live.md) against a saved project.
- For performance changes, run the [Rust benchmark](examples/benchmark.rs) against the same scene, hardware and toolchain on both revisions.

```sh
cargo run --release --locked --example benchmark -- target/release/feta
```

Keep generated projects, local renders and binaries under `out/` or `target/`. In a pull request, describe the user-visible change, how to reproduce it and which checks you ran. Include a before-and-after view for visible changes. If you add a dependency, review its license and update [the notices](THIRD_PARTY.md) as needed.
