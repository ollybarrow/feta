<h1 align="center">Feta Cheese 3D</h1>
<p align="center"><strong>Build in 3D at the speed of thought.</strong></p>

<p align="center">
  <a href="#replay-the-motorcycle"><img src="docs/images/gallery/swarm.gif" width="736" alt="Swarm Replay shows four modelers’ contributions to the Meridian 650. Colored cursors place the frame, wheels, boxer engine, fuel tank and leather luggage."></a>
</p>

<p align="center">
  <strong>4 modelers · 507 named parts · 24 geometry checks passed</strong><br>
  <a href="#replay-the-motorcycle">Replay this build</a> ·
  <a href="#give-a-team-a-brief">Give a team a brief</a> ·
  <a href="#inside-feta">Gallery</a> ·
  <a href="#render-the-bike-in-4k">4K render</a> ·
  <a href="AGENTS.md">Agent guide</a>
</p>

Feta is an open-source **3D modeler for AI agents**, written in Rust. Give a team [one motorcycle brief](benchmarks/meridian-650/brief.txt) and each agent builds a different assembly. Feta joins the parts, checks the fit and sends the renders for review. Every part stays editable, right down to the spokes.

## Replay the motorcycle

With Git, Rust 1.88 or newer and a [desktop GPU](docs/gpu.md), open the project above. The replay runs locally without Blender or an AI account.

```sh
git clone https://github.com/ollybarrow/feta.git
cd feta
cargo run --release --locked --features live --bin feta -- live benchmarks/meridian-650/swarm --swarm
```

Drag to orbit, press **Space** to pause and scrub the timeline to see where a part fits. [Swarm Replay](docs/live.md#watch-a-swarm-replay) animates the saved geometry. Each color identifies a modeler. The team built the [actual parts](benchmarks/meridian-650/swarm/) in parallel. Feta choreographs the pointers for the ten-second replay.

## Render the bike in 4K

<p align="center">
  <a href="benchmarks/meridian-650/heritage/"><img src="docs/images/gallery/heritage.gif" width="720" alt="The Heritage scrambler separates into wheels, engine, exhausts, tank and controls, then comes back together."></a>
</p>

The Heritage scrambler is a separate build with **509 named parts and 37 geometry checks**. Run this example from the checkout with Rust 1.88 or newer. It uses the CPU and requires no AI account.

```sh
cargo run --release --locked --example heritage
```

Open **`out/heritage/heritage.png`** for the 3840 × 2160 render. Beside it are the packed `model.glb`, editable `scene.json` and measurement report `audit.json`. To run again, append `-- out/another-bike` with a new directory name.

The [Rust example](examples/heritage.rs) starts with the touring bike, replays nine recorded edits, applies six finishes and measures the exported GLB before rendering. [See the studio shot, verify the files or make the exploded view](benchmarks/meridian-650/heritage/).

For [4K output](docs/rendering.md#render-in-4k) from your own model, run `feta render model.glb --4k -o hero.png` or `feta preview scene.json --4k -o hero.png`. In MCP, call `preview` with `{"resolution":"4k"}`.

For a [transparent PNG](docs/rendering.md#transparent-and-solid-backgrounds), add `--transparent` to a render or a scene preview. Add `--keep-shadow` to a transparent CPU studio render for a soft ground shadow, or choose a solid background with `--background '#151F34'`.

```sh
target/release/feta render out/heritage/model.glb --transparent --size 1600x1000 -o out/bike.png
```

## Inside Feta

Every frame below comes from a Feta model. Follow a title to try it yourself.

| [Build in assemblies](docs/studio.md#model-several-assemblies-in-parallel) | [Branch the design](benchmarks/meridian-650/scrambler/) |
| :--- | :--- |
| ![The engine, frame, wheels, tank and trim appear in twelve stages.](docs/images/gallery/assembly.gif) | ![A touring motorcycle sheds its luggage, gains off-road tyres and high exhausts, then gets the Heritage finish.](docs/images/gallery/history.gif) |
| The Heritage bike comes together in 12 stages, from bare engine to number plates. | Nine edits turn the tourer into a desert scrambler. The last frame adds the Heritage finish. |
| **[Find the moving parts](docs/mechanics.md)** | **[Recover an editable pattern](docs/reverse.md)** |
| ![Close-up of the front wheel rolling as the fork compresses and steers.](docs/images/gallery/move.gif) | ![A pulley cycles from eight bolt heads to twelve and back.](docs/images/gallery/reverse.gif) |
| Start with a static GLB. Feta finds the wheels, steering axis and suspension, then writes a motion plan. | Give Feta the triangles of a pulley. Change one recovered parameter to go from eight bolt heads to twelve. |
| **[Drive 14 blades with one ring](examples/iris/)** | **[Infer a gear ratio](docs/mechanics.md)** |
| ![A brass camera iris opens and closes inside a knurled blue ring.](docs/images/gallery/iris.gif) | ![A small copper gear drives a larger blue gear in the opposite direction.](docs/images/gallery/gears.gif) |
| Turn the ring 24°. Each leaf pivots 48° the other way. Edit the drive ratio and test the loop. | Feta derives the 3:2 ratio from the teeth and turns the gears in opposite directions. |
| **[Catch a collision](docs/motion.md#try-a-repair)** | **[Repaint by name](docs/model-history.md)** |
| ![The top slide hits the red stop. The repaired slide below stops short.](docs/images/gallery/feed.gif) | ![Six submarine paint schemes with the same glass, skids and portholes.](docs/images/gallery/paint.gif) |
| The top slide hits its stop. Feta tests a shorter stroke and verifies the 50 mm gap shown below it. | Swap the hull and fin colors on the [survey submarine](examples/submarine.json). Leave the glass, skids and portholes alone. |
| **[Move the light](docs/materials.md)** | **[Orbit a tiny world](examples/#made-with-feta)** |
| ![Reflections move over brushed aluminium, green paint, leather, carbon fibre, copper and rubber.](docs/images/gallery/material.gif) | ![A telescope, observatory dome and ladder ride on the back of a giant tortoise.](docs/images/gallery/orbit.gif) |
| See how the same light catches brushed aluminium, clearcoat, leather, carbon fibre, copper and rubber. | One agent built this 471-part observatory from a brief. Orbit the tortoise to find the astronomer’s ladder. |

## Use Claude Code or another agent

Build Feta on the machine running your agent. To connect an existing chat, print the server entry and merge it into the client's settings. For Claude Code the project file is `.mcp.json`.

```sh
cargo build --release --locked
target/release/feta mcp config claude-code --discover
```

[Client setup](docs/agent-interfaces.md#connect-your-client) covers Claude Desktop, Cursor, VS Code, Gemini CLI and Codex. Discovery mode gives the client four entry points to [323 operations](docs/agent-toolkit.md#discover-capabilities). Search by task, request a schema, then call the chosen operation. For hosts with per-tool permissions, use `--compact` or full mode to expose operation names individually.

In a trusted checkout, Claude Code, Codex and Gemini CLI can [check GitHub at chat startup](docs/agent-interfaces.md#chat-update-checks). Feta also checks whenever an MCP connection initializes. Checks never install anything. Set `FETA_UPDATE_CHECK=0` to disable them.

### Give an agent a design problem

Use the [agent toolkit](docs/agent-toolkit.md) to solve sketches, inspect faces and clearances, compare variants, check loads and run the engineering loop directly over MCP or JSON Lines. Call `discover_tools` to see available operations, then `transaction` to apply a set of edits as one undoable change.

Try “Size a printed bore for an 8 mm shaft, make a test gauge and check whether four copies fit a 220 mm bed.” The [printing guide](docs/print-design-tools.md) explains the measurements. The toolkit also includes editable components, CAD profiles, scene layout, geometry construction, mechanical sizing and electrical checks.

The [Python example](examples/agents/beam.py) starts an MCP server and selects the lightest of four aluminium beams that meets a 1 mm deflection limit. It saves the ranking, analysis, scene, GLB and render.

```sh
python3 examples/agents/beam.py target/release/feta out/beam
```

### Run a design study

The [engineering walkthrough](docs/design-tools.md) diagnoses a failing cantilever, repairs it, and compares 256 candidate sections. A second study uses a thermal model to select stock, designs a sensor enclosure, checks its three panels on the print bed and creates a 3MF, drawings and a bill of materials. Add `--step` with [Open CASCADE](docs/parametric-cad.md) installed to build precision STEP as well.

```sh
python3 examples/agents/engineering.py target/release/feta out/studies
```

Browse [9,378 sourced component records](docs/part-library.md), [calibrated image reconstruction](docs/vision-tools.md) and [engineering simulations](docs/physics-tools.md). Use the [manufacturing tools](docs/production-tools.md) for process checks, record [physical measurements](docs/feedback-tools.md) after fabrication and [benchmark agents](docs/coordination-tools.md) on reproducible numerical tasks.

### Take an assembly apart

Use [intelligent disassembly](docs/disassembly.md) to check which parts can slide out and in what order. Try the nine-part speaker driver. Open `cove/viewer.html` to play or reverse the sequence, scrub between steps and highlight individual parts. The same folder includes an animated GLB, exploded scene and removal instructions.

```sh
target/release/feta disassemble examples/disassembly/scene.json --plan examples/disassembly/rules.json -o cove
```

## Explore rough prototypes with /ideas

Try `/ideas A cordless reading lamp for a narrow bedside table` in Claude Code or Gemini CLI. In Codex use `$ideas`. Three parallel agents explore a compact design, an adjustable one and a sculptural one. Each produces a separate editable model. The [Ideas guide](docs/ideas.md) includes a lamp example you can replay offline.

```sh
target/release/feta ideas "A cordless reading lamp" -o out/lamps
```

Open `out/lamps/index.html` to compare the previews and trade-offs, then download any scene or GLB. Add `--count 4` for a modular alternative.

## Give a team a brief

For a new design, [Studio](docs/studio.md) can split the work across two to four modelers. A surveyor sets the measurements. Feta assembles the parts, checks the exported model and sends the renders to an independent reviewer. The team can repair a failed round against the same measurements.

Sign in to your chosen CLI. Studio and Team use Codex by default. Add `--agent claude` to use Claude Code or [configure a custom agent](docs/studio.md#choose-an-agent). Studio makes several agent calls and shares the brief, renders and any supplied references with those sessions.

```sh
cargo build --release --locked
target/release/feta studio \
  "Build a deep-sea research pod on four crab legs. Give it a brass pressure hull, a bubble canopy with a pilot seat, and two articulated sampling claws. Make all four feet meet the seabed." \
  --parallel 3 -o out/nautilus
```

An accepted run leaves `model.glb`, `preview.png` and `source/scene.json` in `out/nautilus/`. For a single agent, start with the [desk lamp walkthrough](docs/first-model.md) or connect through [MCP](docs/agent-interfaces.md#mcp) or [JSON Lines](docs/agent-interfaces.md#json-lines).

To send the same model to CAD, run `target/release/feta build out/nautilus/source/scene.json -o out/nautilus/model.step`. The [export guide](docs/exports.md) covers faceted STEP, binary STL for slicers and OBJ for mesh editors.

## From a scene to CAD and print

```sh
target/release/feta batch examples/cart.json --formats glb,3mf,usdz,fbx,ply,iges,pdf -o cart-files
target/release/feta draw examples/cart.json --view front --section-mm 0 -o section.dxf
target/release/feta manufacture examples/cart.json --wall-mm 1.2
```

Use [drawings](docs/drawings.md) for dimensioned views and sections, [manufacturing checks](docs/manufacturing.md) for wall thickness and repair, and [constraints](docs/parameters.md) to keep related parts aligned. The optional [Open CASCADE tools](docs/cad.md) build precision STEP and IGES solids, perform booleans, round edges and hollow parts. [Import an existing CAD file](docs/cad-import.md) to recover editable geometry.

Use [parametric CAD](docs/parametric-cad.md) to edit a sketch, change a dimension or replay a feature history. Inspect and edit offline. With Open CASCADE installed, rebuild the [pulley](examples/cad/parametric-pulley.json) with eight ports to get its editable design, measured history, STEP, Feta scene, GLB and preview.

```sh
target/release/feta cad history examples/cad/parametric-pulley.json
target/release/feta cad rebuild examples/cad/parametric-pulley.json --set port_count=8 -o pulley
```

[Solve a sketch](docs/parametric-cad.md#solve-a-sketch) offline and inspect its remaining degrees of freedom. With Open CASCADE, the [engineering loop](docs/engineering-loop.md) can adjust selected parameters to pass dimension, manufacturing and motion checks. In this example it moves the stop by 2 mm to clear the carriage while preserving 56 mm of travel.

```sh
target/release/feta cad solve examples/cad/solved-slide.json
target/release/feta engineer examples/cad/solved-slide.json examples/cad/slide-repair.json -o slide
```

## Mount and wire a circuit board

The [Beacon walkthrough](docs/electronics.md) builds a two-layer indicator board, seats it on standoffs, checks M3 clearance and routes two leads around a cable guard. Each stage saves a new editable scene. Open `board/board.html` to trace nets and `wired/model.glb` to inspect the finished model.

```sh
E=examples/electronics
target/release/feta electronics "$E/board.json" --scene "$E/base.json" -o board
target/release/feta assembly board/scene.json "$E/assembly.json" -o mounted
target/release/feta tolerance mounted/scene.json "$E/tolerance.json" -o fit
target/release/feta wiring "$E/wiring.json" --scene fit/scene.json -o wired
```

Use [assembly constraints](docs/assembly.md) independently to solve mates and generate exploded views. Check [manufacturing tolerances](docs/tolerance.md) for sliding and press fits, stack limits and shrinkage compensation. For electronics, see [KiCad exchange](docs/kicad.md) and [board design checks](docs/pcb-checks.md).

## Route wires and connectors

[Build a wiring harness](docs/wiring.md) with plugs, sockets, headers, terminal blocks, splices and cable ties. Try [automatic obstacle avoidance](docs/autorouting.md), [cable trays](docs/trays.md) or [flexible sleeves](docs/sleeves.md). Start with the [two-wire lead](examples/wiring/lead.json) or add a branched harness to an existing scene.

```sh
target/release/feta wiring check examples/wiring/sensor-harness.json
target/release/feta wiring examples/wiring/sensor-harness.json -o harness
```

Open `harness/wiring.html` to trace each connection and inspect the pin assignments. The directory includes an editable scene, a 3D GLB, a printable SVG diagram, a bill of materials and a wire cut list. Review the warnings and verify generic connector dimensions against the actual parts.

## Prepare a 3D print

Start with the [calibration models](docs/print-calibration.md) or open a Feta scene, STL, 3MF, OBJ, static GLB, STEP or IGES file. Use `print estimate` for a quick material quote. Use `print prepare` to arrange a plate, check the mesh and preview each layer offline.

```sh
target/release/feta print estimate examples/printing/calibration/cube.json --material petg
target/release/feta print prepare examples/printing/calibration/pins.json --copies 4 -o pin-plate
```

Open `pin-plate/layers.html` to rotate the plate, highlight overhangs and step through the layers. Review `report.json` for checks and estimates. The directory also contains a Z-up 3MF and STL for your slicer. With [PrusaSlicer installed locally](docs/printing.md#slice-locally), `print slice` adds FDM G-code or resin SL1 masks and an interactive viewer. `print inspect` reads existing jobs. [Choose a profile](docs/printing.md) for your printer and verify the resulting file before use. Feta never sends a job to a printer.

## Watch the team work

[![The Studio timeline shows the modelers’ contributions, a rejected assembly and its repair.](docs/images/gallery/live.gif)](docs/live.md)

Open the [live view](docs/live.md) to see each assembly arrive. Pick a measurement to find the parts it checks. Pause, change the brief and compare the repair with the previous model from the same angle.

```sh
cargo build --release --locked --features live
target/release/feta live out/nautilus
```

Choose **[Swarm](docs/live.md#watch-a-swarm-replay)** to watch the model come together in 3D. Animated cursors follow parts from each modeler. Scrub back to see how the pieces fit, or save a 10-second MP4 with FFmpeg installed.

```sh
target/release/feta live out/nautilus --swarm --movie out/nautilus.mp4
```

Replaying a project uses no agent calls. For a new build, add `--live` to Studio. Choose a [generation mode](docs/quality.md) to set a budget. **Sketch** makes one draft. **Studio** adds repair rounds. **Professional** compares independent designs. **Masterpiece** keeps refining the winner while the comparisons show progress and budget remains.

```sh
target/release/feta studio "A red enamel mushroom lamp with ivory spots and a brass pull chain" \
  --mode masterpiece --lanes 2 --max-calls 13 --max-seconds 650 --live -o out/lamp
```

For a [headless machine](docs/live.md#work-without-a-display), the default build can inspect a timeline with `feta live out/nautilus --json` and export a checkpoint in the [supported model and drawing formats](docs/exports.md).

## Take the bike further

Once you have built the CLI and run the Heritage example, try these two commands. The first infers a rig from the static model. The second exports the exploded view shown in the [4K walkthrough](#render-the-bike-in-4k).

```sh
target/release/feta understand out/heritage/model.glb -o out/rolling
target/release/feta animate out/heritage/scene.json \
  benchmarks/meridian-650/heritage/explode.json -o out/exploded
```

Open either output’s `model.glb` in an animation viewer with meshopt support. Inspect the inferred joints in `out/rolling/proposal.json`. The motion illustrates how the parts fit together. It does not certify real-world operation.

<details>
<summary><strong>Compare the two branches or restore a revision</strong></summary>

```sh
sh benchmarks/meridian-650/scrambler/run.sh
bike=out/meridian-650-scrambler/bike
target/release/feta log "$bike" scrambler
target/release/feta show "$bike" scrambler '@boxer'
target/release/feta diff "$bike" main scrambler
```

The [replay](benchmarks/meridian-650/scrambler/) keeps the tourer on `main` and checks file hashes against Rust 1.88 on macOS arm64. Learn how to [lock groups, merge one assembly or restore an earlier design](docs/model-history.md).

</details>

## Reference

| Task | Guides |
| --- | --- |
| Connect an agent | [Agent instructions](AGENTS.md) · [Skills](.agents/skills/) · [Protocol examples](docs/agent-interfaces.md) · [Rust example](examples/heritage.rs) |
| Make a model | [Examples](examples/) · [Geometry](docs/model-format.md) · [Parameters](docs/parameters.md) · [History](docs/model-history.md) |
| Work from a mesh | [Reverse engineering](docs/reverse.md) · [Automatic mechanical understanding](docs/mechanics.md) · [Animation and repair](docs/motion.md) |
| Set up a shot | [Materials](docs/materials.md) · [CPU rendering](docs/rendering.md) · [GPU previews and live orbit](docs/gpu.md) |
| Check and deliver | [Measurements](docs/measurements.md) · [GLB, STEP, STL, OBJ and LODs](docs/exports.md) · [Export benchmark](benchmarks/meridian-650/) |

Build from source for these features. The [v0.1.0 binaries](https://github.com/ollybarrow/feta/releases/tag/v0.1.0) predate Studio and Packed exports. For viewers without meshopt support, use `feta build scene.json --standard -o model.glb`.

[Contributing](CONTRIBUTING.md) · [MIT license](LICENSE) · [Third-party notices](THIRD_PARTY.md)
