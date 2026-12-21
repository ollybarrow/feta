# Contributing to Feta

Use Rust 1.88 or newer with rustfmt and Clippy. Build and test from the repository root. The test suite uses local fixtures for AI workers and does not require a signed-in account.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --release --locked --all-targets
cargo build --release --locked
```

For the [optional CAD kernel](docs/cad.md), use a Python environment with `cadquery-ocp` installed. The following commands run the precision geometry, import and end-to-end CLI checks.

```sh
export FETA_CAD_PYTHON="$HOME/.local/share/feta/cad/bin/python"
"$FETA_CAD_PYTHON" -IB -m unittest discover -s tests -p 'cad_*.py'
cargo test --release --locked --test delivery --test cad_history --test cad_loft --test cad_tools --test engineer -- --ignored
```

The [printing workflow](docs/printing.md) has an optional integration test. With a local PrusaSlicer installation, run `cargo test --release --locked --test printing -- --ignored` to generate and inspect both G-code and SL1 output in a temporary directory.

## Keep source files focused

Keep each source file at **200 physical lines or fewer** after formatting. Count comments and blank lines. Run the same check as the full test suite with `cargo test --locked --test source_layout`. It covers Rust, Python, shell scripts, shaders, embedded web assets, templates and source schemas. Model fixtures, benchmark data, documentation and generated files have separate formats.

- Split by responsibility. Keep the entry point and its public API stable. Put implementation details in named child modules with the narrowest useful visibility.
- Move tests into a sibling `tests.rs` or a directory of related cases. Keep integration helpers beneath their test target so Cargo does not create extra binaries.
- Give tool registration a single entry in the [registry](src/operations/catalog/registry.rs). Keep `descriptors` and `run` in the same provider. Preserve the registration order and review side effects in [the catalogue](src/operations/catalog.rs).
- Keep offline viewers self-contained. Split markup, scripts and styles in the source tree and embed them in the delivered page at build time. The [G-code viewer](src/printing/gcode/template.rs) shows the pattern.

## Find the implementation

| Area | Source |
| --- | --- |
| Scene types and geometry | [model](src/model/) and [session](src/session/) |
| Semantic edits, revisions and merges | [semantic](src/semantic/), [project](src/project/) and [history](src/history/) |
| CLI, MCP and JSON Lines | [main](src/main.rs), [operations](src/operations/) and [protocol](src/protocol/) |
| Tool discovery and dispatch | [Registry](src/operations/catalog/registry.rs), [search](src/operations/catalog/search.rs), [dispatch](src/operations/dispatch.rs) and [MCP calls](src/protocol/mcp/call.rs) |
| Workflows and saved projects | [Planner](src/operations/intelligence/plan.rs), [execution](src/operations/intelligence/plan/workflow/runner.rs) and [project storage](src/operations/project_memory/) |
| Agent selection and startup | [CLI adapters](src/agent.rs), [Studio worker protocol](src/studio/backend.rs), [MCP config](src/agent_config.rs) and [GitHub checks](src/updates.rs) |
| Agent teams and visual review | [team](src/team/) and [studio](src/studio/) |
| Generation budgets and live controls | [quality](src/studio/quality.rs), [control](src/studio/control.rs) and [live view](src/live/) |
| Rendering and measurements | [preview](src/preview/), [inspect](src/inspect/) and [audit](src/audit/) |
| Engineering | [Assembly mates](src/assembly/), [PCB checks and KiCad](src/electronics/), [tolerances](src/tolerance/), [shared output](src/engineering.rs) and [workflow tests](tests/engineering.rs) |
| Wiring | [Connector geometry, routing, connectivity and diagrams](src/wiring/), [CLI](src/engineering_cli.rs) and [integration tests](tests/wiring.rs) |
| 3D printing | [Print preparation, viewers, slicer and 3MF input](src/printing/), [CLI](src/printing_cli.rs) and [end-to-end tests](tests/printing.rs) |
| CAD, drawings and manufacturing | [feature history](src/cad/history.rs), [CAD bridge](src/cad/), [exchange formats](src/exchange/), [drawings](src/drawing/) and [manufacturing checks](src/manufacture/) |
| GLB encoding and optimization | [glb](src/glb/), [optimize](src/optimize/), [simplify](src/simplify/) and [lod](src/lod/) |

## Verify a change

For each meaningful change, update [Unreleased](CHANGELOG.md#unreleased) in the same commit. Group related changes under Added, Changed or Fixed and describe the impact on users or maintainers. Include migration steps when defaults change. At release time, move those entries under the version and date of the Git tag and start a fresh Unreleased section.

- For a bug, include a small failing scene or command sequence and the expected result. Add a regression test in the relevant module or in [tests](tests/).
- For geometry or export changes, compare [the touring bike](benchmarks/meridian-650/) before and after. Inspect the rendered views as well as the measurement report.
- For model history changes, [replay the scrambler](benchmarks/meridian-650/scrambler/). Check that both the old and new revisions still export correctly.
- For agent integrations, run `FETA_UPDATE_CHECK=0 cargo test --locked --lib --bin feta --test agent_config --test update_check --test studio_agents --test team_agents`. Local fixtures exercise provider responses and version checks without credentials.
- For [motion planning](docs/motion-paths.md), run `cargo test --locked --lib --test route_motion --test route_turn --test tool_expansion` and the motion editor checks. Compare the direct and routed transfer in the Flux example. For [turns](docs/motion-turns.md), check the synthesizer passing through the gate and replay the motion in the editor.
- For [motion coordination](docs/motion-coordination.md), run `cargo test --locked --lib --test coordinate_motion --test route_motion --test route_turn` and the motion editor checks. Compare 96 small schedules against exhaustive search with `python3 -B tests/coordinate_motion/crosscheck.py target/debug/feta`. Use `python3 -B tests/motion_editor/coordinate.py target/debug/feta` with Playwright and Chromium for the offline comparison and export. Run `python3 -B tests/motion_editor/turns.py target/debug/feta` to check signed rotation and waypoint navigation. For [acceleration and braking](docs/motion-ramps.md), run `python3 -B tests/motion_editor/ramps.py target/debug/feta` and compare the two Express schedules.
- For [joint timing](docs/joint-timing.md), run the Relay example with `--timing examples/motion/relay-timing.json` and check the scheduled holds. Run `python3 -B tests/motion_editor/joint_timing.py target/debug/feta` with Playwright and Chromium to check peak navigation and clock changes.
- For [joint path planning](docs/joint-paths.md), run `cargo test --locked --lib --test joint_path` and the motion editor review checks. Run the [barrier example](examples/agents/barrier.py) and compare the direct and planned gaps. Replaying the returned motion must reproduce the same GLB. For [Cartesian goals](docs/cartesian-goals.md), run the [Relay example](examples/agents/relay.py) and `python3 -B tests/motion_editor/goals.py target/debug/feta` with Playwright and Chromium.
- For [inverse kinematics](docs/inverse-kinematics.md), run `cargo test --locked --lib --test solve_motion`, `python3 -B tests/motion_editor/ik.py target/debug/feta` and `python3 -B tests/motion_editor/orientation.py target/debug/feta` with Playwright and Chromium. Run the [inspection example](examples/agents/inspection.py) and compare the two paths under the gauge. Check the [camera rig](docs/inverse-kinematics.md#control-orientation) in the pose review.
- For [motion envelopes](docs/motion-envelope.md), run `cargo test --locked --test motion_envelope` and `python3 -B tests/motion_editor/envelope.py target/debug/feta` with Playwright and Chromium. Run the [probe example](examples/agents/envelope.py) to check reuse in a second layout.
- For [clearance review](docs/motion-review.md), run `cargo test --locked --lib --test motion_review` and the motion editor checks. With Python Playwright and Chromium, run `python3 -B tests/motion_editor/review.py target/debug/feta` to compare the blocked and turning transfers, invalidate measurements on edit and replay the export.
- For the [motion editor](docs/motion-editor.md), run `cargo test --locked --test motion_editor` and `node --test tests/motion_editor/*.mjs` with Node.js 20 or newer. The pose comparison uses `target/debug/feta` or `FETA_BIN`. With Python Playwright and Chromium, run `python3 tests/motion_editor/browser.py target/debug/feta` to author and replay a motion plan. Set `CHROMIUM` to use an existing Chromium executable.
- For the [shot director](docs/video-director.md), run `cargo test --locked --test video_director` and `node --test tests/video_director/*.mjs` with Node.js 20 or newer. The camera comparison uses `target/debug/feta` or `FETA_BIN`. With Python Playwright and Chromium, run `python3 tests/video_director/browser.py target/debug/feta` to verify picking, editing and native rendering. Set `CHROMIUM` to use an existing Chromium executable.
- For the [offline callout editor](docs/video-editor.md), run `cargo test --locked --test video_editor` and `node tests/video_editor/core.mjs` with Node.js 20 or newer. With Python Playwright and Chromium, run `python3 tests/video_editor/browser.py target/debug/feta` to pick a part and render the downloaded labels. Set `CHROMIUM` to use an existing Chromium executable.
- For Studio changes, test the default build and run `cargo test --locked --features live --bin feta --test live --test quality --test controls`. On a GPU desktop, check [timeline playback and comparison](docs/live.md) against a saved project.
- For performance changes, run the [Rust benchmark](examples/benchmark.rs) against the same scene, hardware and toolchain on both revisions.

```sh
cargo run --release --locked --example benchmark -- target/release/feta
```

Keep generated projects, local renders and binaries under `out/` or `target/`. In a pull request, describe the user-visible change, how to reproduce it and which checks you ran. Include a before-and-after view for visible changes. If you add a dependency, review its license and update [the notices](THIRD_PARTY.md) as needed.
