# Feta Cheese 3D

**Build in 3D at the speed of thought.**

Feta is an open-source 3D modeler for AI agents, written in Rust. An agent designs a scene from named parts. Feta builds the geometry, renders it, checks measurements and exports a self-contained GLB. Every design can have branches and a history of its own.

[![The green Meridian 650 touring motorcycle on main beside its raised, knobby-tyred No. 73 scrambler variant](docs/images/meridian.jpg)](benchmarks/meridian-650/scrambler/)

*One motorcycle, two branches.* An agent turned the Meridian 650 into a desert scrambler in nine edits. It raised the chassis, locked the boxer engine and fitted high exhausts. [Replay the conversion](benchmarks/meridian-650/scrambler/) or [read the brief](benchmarks/meridian-650/scrambler/brief.txt).

## Try it locally

With Git and Rust 1.88 or newer, build the touring bike and render it from several angles. This example needs no AI account, GPU or Blender.

```sh
git clone https://github.com/ollybarrow/feta.git
cd feta
cargo build --release --locked
mkdir -p out
target/release/feta build benchmarks/meridian-650/scene.json -o out/touring.glb
target/release/feta render out/touring.glb -o out/views --camera benchmarks/meridian-650/camera.json
```

Open `out/views/hero.png` for the preview or `out/touring.glb` in a 3D viewer. Packed exports use meshopt compression. Add `--standard` to the build command for a [core glTF 2.0 file](docs/exports.md).

Build from source for the current features. The [v0.1.0 release](https://github.com/ollybarrow/feta/releases/tag/v0.1.0) predates Studio, model history and Packed exports.

## Make a model from a prompt

With a signed-in Codex CLI, Studio can split a brief across modelers, inspect their combined GLB and send problems back for repair.

```sh
target/release/feta studio "Build a vintage touring bicycle with a lugged steel frame, spoked wheels, a leather saddle and canvas bags." --parallel 3 -o out/tourer
```

On acceptance, Studio saves `model.glb`, `preview.png` and the editable `source/scene.json` in `out/tourer/`. Agents can also work directly through the [CLI](docs/first-model.md), [MCP](docs/agent-interfaces.md#mcp) or [JSON Lines](docs/agent-interfaces.md#json-lines).

## Work on a branch

After the build above, replay the recorded edits offline. The script keeps the touring bike on `main` and creates a `scrambler` branch. Its [strict file checks](benchmarks/meridian-650/scrambler/) use Rust 1.88 on macOS arm64 as the reference.

```sh
sh benchmarks/meridian-650/scrambler/run.sh
bike=out/meridian-650-scrambler/bike
target/release/feta log "$bike" scrambler
target/release/feta show "$bike" scrambler '@boxer'
target/release/feta diff "$bike" main scrambler
```

Agents give parts roles and group them into assemblies. Feta applies edits to the selected parts, protects locked groups and rejects stale revisions. You can [merge a whole branch, bring over one assembly or restore an earlier design](docs/model-history.md).

## Guides

| I want to… | Start here |
| --- | --- |
| Build a first model | [Desk lamp walkthrough](docs/first-model.md) · [Example scenes](examples/) |
| Connect an agent | [MCP and JSON Lines](docs/agent-interfaces.md) · [Agent instructions](AGENTS.md) |
| Coordinate a team | [Studio, references and parallel builds](docs/studio.md) |
| Define geometry and materials | [Scene format](docs/model-format.md) · [Semantic groups and history](docs/model-history.md) |
| Verify and deliver a model | [Measurements](docs/measurements.md) · [GLB export and optimization](docs/exports.md) |

[Contributing](CONTRIBUTING.md) · [MIT license](LICENSE) · [Third-party notices](THIRD_PARTY.md)
