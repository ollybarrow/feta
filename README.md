<h1 align="center">Feta Cheese 3D</h1>
<p align="center"><strong>Build in 3D at the speed of thought.</strong></p>

<p align="center">
  <a href="#agent-quickstart">Agent quickstart</a> ·
  <a href="#choose-a-workflow">Choose a workflow</a> ·
  <a href="#use-claude-code-or-another-agent">Connect an agent</a> ·
  <a href="#inside-feta">Gallery</a> ·
  <a href="#working-on-feta">Code map</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

Feta is an open-source **3D modeler for AI agents** written in Rust. Edit named parts in JSON, render a preview and check the exported model against measurements. Use the CLI for files or keep a scene open through MCP or JSON Lines.

<p align="center">
  <a href="#replay-the-motorcycle"><img src="docs/images/gallery/swarm.gif" width="736" alt="Swarm Replay shows four modelers’ contributions to the Meridian 650. Colored cursors place the frame, wheels, boxer engine, fuel tank and leather luggage."></a><br>
  <strong>4 modelers · 507 named parts · 24 geometry checks passed</strong><br>
  <a href="#replay-the-motorcycle">Replay this build</a> ·
  <a href="#give-a-team-a-brief">Give a team a brief</a> ·
  <a href="#render-the-bike-in-4k">4K render</a> ·
  <a href="#direct-a-product-film">Make a video</a>
</p>

## Agent quickstart

- **Already connected to Feta?** Ask `discover_tools` for `{"query":"check for collisions","limit":3}` and read `ranked` first. [Inspect the session](#find-and-call-a-tool) before editing. Keep the same connection through export.
- **Using a shell?** [Try the cart](#build-and-check-the-cart), [find a tool by task](#find-and-call-a-tool) or [make a lamp from a prompt](docs/first-model.md).
- **Continuing a project?** Use [project memory](docs/project-memory.md) to recover the brief, decisions and open tasks. [Plan and run checks](docs/task-cli.md) against the saved model.
- **Changing Feta itself?** Start with the [code map and tests](#working-on-feta).

Read [AGENTS.md](AGENTS.md) for project instructions. For the [once-per-chat update check](docs/agent-interfaces.md#chat-update-checks), reuse a fresh hook or MCP startup result. Checks never install updates. `FETA_UPDATE_CHECK=0` disables them.

### Build and check the cart

Run this block from the [repository root](docs/first-model.md#build-the-current-cli) with Rust 1.88+ and a POSIX shell. The [cart](examples/cart.json) runs on CPU without an AI account. Each run creates a fresh working copy under `out/`.

```sh
cargo build --release --locked
mkdir -p out
work=$(mktemp -d out/cart.XXXXXX)
cp examples/cart.json "$work/scene.json"
target/release/feta inspect "$work/scene.json"
target/release/feta preview "$work/scene.json" -o "$work/preview.png"
target/release/feta build "$work/scene.json" -o "$work/model.glb"
target/release/feta audit "$work/model.glb" examples/cart-measurements.json > "$work/audit.json" &&
  cat "$work/audit.json"
```

Look for **7 parts** in `inspect` and `"pass":true` in `$work/audit.json`. Open `$work/preview.png` to check the deck and wheels. The [8 checks](examples/cart-measurements.json) include floor contact and an 800 mm wheelbase.

**Optional failure test** — In the copy, move both `wheel.back.*` centers from Z = −0.40 to −0.25 m. Rebuild and repeat the audit. It exits nonzero and flags `Rear station` and `Wheelbase`. The wheelbase is now 150 mm short. Keep the plan fixed while repairing the geometry.

### What to keep and deliver

1. **Source** — Use **Y up** and stable part names in [scene JSON](docs/model-format.md). [Scene and part units](docs/units.md) default to metres. Set `unit` to `mm`, `cm`, `m` or `in` on input. Run `target/release/feta schema` for the format. [Parametric CAD](docs/parametric-cad.md) uses **millimetres**. Keep `design.json` for formulas and feature history.
2. **Evidence** — Inspect the preview, measurements, warnings and `pass` flags. Report assumptions and any failed checks.
3. **Files** — Deliver `scene.json`, `preview.png` and `model.glb` from the same revision, plus requested formats and reports. Packed GLB needs meshopt support. Add `--standard` to `build` for other viewers.

## Choose a workflow

| User request | Start with | Check before delivery |
| --- | --- | --- |
| Position a part or assembly from measured 3D points | [Landmark registration](docs/landmark-registration.md) · [MCP example](examples/agents/register.py) |
| Extrude a plate with holes and slots to a curve tolerance | [Profile extrusion](docs/profile-extrusion.md) · [MCP example](examples/agents/plate.py) |
| Fit a curved panel to measurements and verify the exported shape | [Measured surfaces](docs/spline-surfaces.md) · [MCP example](examples/agents/surface.py) |
| Make a model or edit named parts | [Scene format](docs/model-format.md) · [Examples](examples/) · [Revision history](docs/model-history.md) | Part names, units and [measurements](docs/measurements.md) |
| Compare concepts or build a complete design | [Ideas](#explore-rough-prototypes-with-ideas) for alternatives · [Studio](#give-a-team-a-brief) for one reviewed model | Gallery trade-offs or Studio acceptance in `status.json` |
| Edit an STL, OBJ, GLB or STEP | [Recover a mesh](docs/reverse.md) · [Import CAD](docs/cad-import.md) | Recovered dimensions and any retained mesh sections |
| Change dimensions or produce STEP | [Parametric CAD](#from-a-scene-to-cad-and-print) · [Engineering loop](docs/engineering-loop.md) | Sketch constraints and whether STEP needs precision solids |
| Check fit, motion or removal order | [Mates](docs/assembly.md) · [Tolerances](docs/tolerance.md) · [Animation](docs/motion.md) · [Exploded views](#take-an-assembly-apart) | Clearances, collisions and blocked moves |
| Mount a PCB or route a harness | [Board workflow](#mount-and-wire-a-circuit-board) · [Wiring](#route-wires-and-connectors) | Pin assignments, fit and routing warnings |
| Prepare a print or drawings | [3D printing](#prepare-a-3d-print) · [Drawings](docs/drawings.md) · [Manufacturing](docs/manufacturing.md) | Wall thickness, build volume and layer preview |
| Compare engineering options | [Design study](#run-a-design-study) · [Physics](docs/physics-tools.md) · [Parts library](docs/part-library.md) | Load assumptions, source dimensions and selection criteria |
| Test an edit before committing | [Guarded editing](docs/guarded-edits.md) · [Run the Python example](examples/agents/guarded_edit.py) | Part selection, design intent, dependency checks and bounded visual repair |
| Find a visual defect or identify the part under a pixel | [Visual review](docs/visual-review.md) · [Control panel example](examples/vision/panel.json) | Named blockers, visibility, edge contrast and reference differences |
| Compare product finishes | [Switchable GLB materials and offline gallery](docs/looks.md) | Original and alternate finishes from the same camera |
| Render or convert a model | [Materials](docs/materials.md) · [4K and transparency](docs/rendering.md) · [Export formats](docs/exports.md) | Framing, scale and viewer compatibility |
| Move an assembly around obstacles | [3D path planner](docs/motion-paths.md) | Slide and turn through waypoints, check clearances and export an animated GLB |
| Coordinate crossing paths | [Motion coordination](docs/motion-coordination.md) | Schedule up to four moving assemblies, [coordinate turns](docs/motion-rotors.md) and [set speed and acceleration limits](docs/motion-ramps.md) |
| Set an arm’s speed and acceleration | [Joint timing](docs/joint-timing.md) | Check deadlines, extend travel while keeping station holds and jump to peak rates in 3D |
| Pick up, scan and deliver a crate | [Cartesian goals](docs/cartesian-goals.md) | Give an arm timed 3D positions and rotations, plan around two guards and check each stop |
| Get a jointed arm past an obstacle | [Joint path planning](docs/joint-paths.md) | Keep pickup and delivery times, find a detour and compare the two motions in 3D |
| Move a tool along a 3D path | [Inverse kinematics](docs/inverse-kinematics.md) | Solve hinge and slider keys from timed positions and orientations, then compare the result with the original motion |
| Reserve space around moving parts | [Motion envelopes](docs/motion-envelope.md) | Slice the swept space and reuse it as editable boxes or a static GLB |
| Diagnose a collision | [3D clearance review](docs/motion-review.md) | Scrub to the closest parts, compare moves and export a revised plan |
| Animate parts in 3D | [Offline motion editor](docs/motion-editor.md) | Pick pivots, keyframe hinges and sliders and export a motion plan |
| Frame a film in 3D | [Offline shot director](docs/video-director.md) | Orbit the model, track moving parts and export an editable storyboard |
| Edit labels on a film | [Offline callout editor](docs/video-editor.md) | Click parts, drag labels and export the timing as JSON |
| Label a moving part | [Tracked callouts](docs/video-callouts.md) · [Ember cue sheet](examples/video/ember-callouts.json) | Timing, visible targets and transparent graphics |
| Composite or guide a video edit | [Render passes and offline viewer](docs/render-passes.md) | Matching colour, depth, normals, part IDs and selection masks |
| Film a product or create a turntable loop | [Camera storyboards](docs/video.md) · [Five-shot example](examples/video/ember.json) | Subject visibility, crop, cuts and output dimensions |

## Use Claude Code or another agent

### Connect over MCP

After building Feta, print a server entry for Claude Code.

```sh
target/release/feta mcp config claude-code --discover
```

Merge the entry into `.mcp.json` and reload the client. The command leaves settings untouched. Substitute `codex`, `gemini`, `cursor`, `vscode` or `claude-desktop` for other [clients](docs/agent-interfaces.md#connect-your-client). For Codex, decode the `toml` field before merging it into `~/.codex/config.toml`.

### Find and call a tool

Describe the task in plain English. [Tool search](docs/agent-toolkit.md#search-by-task) runs locally and never calls a match. Try it from the shell.

```sh
target/release/feta tools "take this speaker apart" --details
target/release/feta tools --name plan_disassembly
```

The first command ranks `plan_disassembly` and `exploded_view`. The second shows the exact input schema and example. Use `ranked` for the order across groups and `groups` for details.

MCP discovery mode exposes four tools for the [operation catalogue](docs/agent-toolkit.md#discover-capabilities). Use `check_update` for version checks. After initialization, these [MCP `tools/call` parameters](docs/agent-interfaces.md#mcp) find `inspect`, get its schema and read the scene.

```jsonl
{"name":"discover_tools","arguments":{"query":"how many parts?","details":true,"limit":3}}
{"name":"tool_schema","arguments":{"name":"inspect"}}
{"name":"call_tool","arguments":{"name":"inspect","arguments":{}}}
```

Check the operation inside `call_tool` before approving file writes or worker launches. For per-tool permissions, launch `target/release/feta mcp --compact` or `target/release/feta mcp` and call operations directly. In any mode, `discover_tools` with `{"name":"put"}` returns the definition of `put`.

### Plan a job and resume it later

Use `plan_design` for a brief with several tasks. Read `missingInputs`, fill the relevant step arguments and pass the returned `workflow` to `run_workflow`. It checks a copy of the scene. Review each step and any proposed geometry before using `load`. Text requirements remain on the manual review list.

Try the same [workflow from the CLI](docs/task-cli.md) with the cart from the quickstart.

```sh
target/release/feta units "$work/scene.json" --unit mm
target/release/feta plan "Check the cart for rendering" --scene "$work/scene.json" > "$work/plan.json"
target/release/feta workflow "$work/plan.json" --scene "$work/scene.json"
```

Use [`check_scale`](docs/check-scale.md) with `expectedSize` for a dimension check. With no target, it reports measurements and flags unusual sizes. On request, [`save_project`](docs/project-memory.md) records a named handoff locally. Use `list_projects` and `resume_project` in a later chat. A saved workflow or scene stays inactive until explicitly used.

### Run a JSON Lines session

Start `target/release/feta serve` and send one request per line to the **same process**. This example assumes a fresh session.

```jsonl
{"op":"inspect","args":{}}
{"op":"put","args":{"ifRevision":0,"part":{"name":"base","unit":"mm","shape":{"type":"box","size":[100,10,60]}}}}
{"op":"check_scale","args":{"unit":"mm","expectedSize":[100,10,60],"ifRevision":1}}
{"op":"inspect","args":{"name":"base"}}
{"op":"preview","args":{"size":128}}
{"op":"export","args":{"format":"glb","ifRevision":1}}
{"op":"export","args":{"format":"json","ifRevision":1}}
```

The session starts empty at revision 0. The second `inspect` shows a **100 × 10 × 60 mm** base at revision 1. In full or compact MCP, use each `op` as the tool name and `args` as its arguments. In discovery mode, pass them to `call_tool` as `name` and `arguments`.

- **Parametric assemblies** — [Generate and revise named parts](docs/assembly-recipes.md) with `model_recipe`. [Fit up to four dimensions together](docs/joint-fit.md), [fit a rocker to a requested swing](docs/fit-linkage.md), [fit gears on fixed pins](docs/fit-gears.md), [drive a rocker directly from a gear](docs/fit-geared-rocker.md), [fit adjustable shelves](docs/fit-shelf-pins.md), [cut fixed joints](docs/fit-dados.md), lock approved parts and validate the assembly in one transaction.
- **Edits** — Pass the latest revision as `ifRevision` where supported. On conflict, inspect again. Group changes in a [transaction](docs/agent-toolkit.md#make-a-reversible-change). Review proposed scenes before adopting them with `load`.
- **Files** — For [JSON Lines](docs/agent-interfaces.md#json-lines), check `ok` and decode `result.pngBase64` or `result.dataBase64`. For [MCP](docs/agent-interfaces.md#mcp), check `isError` and retrieve images and resources from `content`. Attach files through the client when the server filesystem is remote.

## Worked examples

Run from the repository root after the [CLI build](#build-and-check-the-cart). Create the `out/` parent if needed and choose a fresh destination for each example.

### Give an agent a design problem

> Size a printed bore for an 8 mm shaft, make a test gauge and check whether four copies fit a 220 mm bed.

Run `python3 examples/agents/clearance.py target/release/feta`. The [example](examples/agents/clearance.py) uses MCP discovery to select [print design tools](docs/print-design-tools.md) and pass measurements between them.

### Run a design study

The [beam example](examples/agents/beam.py) picks the lightest beam within a 1 mm deflection limit. The [engineering walkthrough](docs/design-tools.md) compares 256 sections and produces an enclosure, drawings, 3MF and bill of materials.

```sh
python3 examples/agents/beam.py target/release/feta out/beam
python3 examples/agents/engineering.py target/release/feta out/studies
```

### Pick a part in 3D

Run `feta visualize examples/disassembly/scene.json -o speaker.html` and open the file in a WebGL browser. Tap a screw, type `make this black`, then choose **Preview**, **Apply** and **Save scene**. [Present and edit a model](docs/disassembly.md#present-and-edit-a-model) covers open surfaces, agent requests and a snowboard rack with reversible motion.

Choose **Build station → Measure** to [measure two points](docs/viewer-measure.md), save the checks or request a change. Use [Move B](docs/placement.md) to drag one part or [set the gap between surfaces](docs/surface-gap.md), compare the preview and verify the revised GLB. Choose [Equal gaps](docs/equal-gaps.md) to space a row between fixed ends and save a recipe for an agent.

To [review a revision](docs/disassembly.md#compare-two-revisions), run `feta visualize current.json --compare before.json -o review.html`. Drag the divider across the model or step through the changed parts. Both sides stay at the same scale as you orbit and zoom.

To [fit a missing dimension](docs/recipe-calibration.md), give a recipe named surface measurements and bounds for one parameter. Run `python3 -B examples/agents/calibrate.py feta -o out/fitted --view` to recover the intake depth and display width, then inspect both revisions offline.

### Draw illustrated assembly instructions

Use [build-diagrams](.agents/skills/build-diagrams/SKILL.md) or write a [guide plan](docs/assembly-guide.md) for your model, CSV parts list and written steps. Run the example to get a searchable A4 PDF, step pictures and an offline page with an illustrated inventory.

```sh
mkdir -p out
target/release/feta guide examples/guide/scene.json examples/guide/guide.json -o out/manual
target/release/feta guide check examples/guide/scene.json examples/guide/guide.json -o out/manual
```

### Take an assembly apart

```sh
target/release/feta disassemble examples/disassembly/scene.json --plan examples/disassembly/rules.json -o out/cove
```

Open **`out/cove/viewer.html`** to play or reverse the speaker assembly. The three screws lift out before the lid. [Disassembly](docs/disassembly.md) checks straight withdrawal of separate closed parts. Read `report.json` for blockers before sharing `animated.glb` and `exploded.json`.

## Explore rough prototypes with /ideas

Try `/ideas A cordless reading lamp for a narrow bedside table` in Claude Code or Gemini CLI, or `$ideas` in Codex. Each agent designs a complete alternative. To compare three [saved drafts](docs/ideas.md#try-the-lamp-example-offline) offline, run this command and open `out/lamps/index.html`.

```sh
target/release/feta ideas "A cordless reading lamp for a narrow bedside table" --collect examples/ideas -o out/lamps
```

For a new brief, sign in to your [chosen agent CLI](docs/studio.md#choose-an-agent) and omit `--collect examples/ideas`. This starts three workers. Add `--count 4` for a fourth concept.

## Give a team a brief

[Studio](docs/studio.md) builds **one model**. A surveyor sets measurements, parallel agents build assemblies and a reviewer checks the merged result. Repairs use the original measurements.

Sign in to Codex CLI or add `--agent claude` for Claude Code. [Agent calls](docs/studio.md#choose-an-agent) share briefs, references and renders with those sessions. Limit the [budget](docs/quality.md) with `--max-calls` and `--max-seconds`.

```sh
target/release/feta studio \
  "Build a deep-sea research pod on four crab legs. Give it a brass pressure hull, a bubble canopy with a pilot seat, and two articulated sampling claws. Make all four feet meet the seabed." \
  --parallel 3 -o out/nautilus
```

Check `out/nautilus/status.json` for acceptance. On success, deliver `model.glb`, `preview.png` and the merged `source/scene.json`, which includes repairs. [Watch the team](#watch-the-team-work) or run `target/release/feta live out/nautilus --json` without a display.

## From a scene to CAD and print

**Scene exports** use sampled surfaces. Use [batch export](docs/exports.md) for several formats, [draw](docs/drawings.md) for sections and [manufacture](docs/manufacturing.md) to check walls.

```sh
target/release/feta batch examples/cart.json --formats glb,3mf,usdz,fbx,ply,iges,pdf -o out/cart-files
target/release/feta draw examples/cart.json --view front --section-mm 0 -o out/section.dxf
target/release/feta manufacture examples/cart.json --wall-mm 1.2
```

Plain `build` exports **faceted STEP**. For **precision solids**, use [Open CASCADE](docs/cad.md#install-the-optional-cad-kernel). The CLI can inspect [feature history](docs/parametric-cad.md) and [solve sketches](docs/parametric-cad.md#solve-a-sketch) without the kernel.

```sh
target/release/feta cad history examples/cad/parametric-pulley.json
target/release/feta cad solve examples/cad/solved-slide.json
```

With the optional kernel installed, rebuild an eight-port pulley or run the [engineering loop](docs/engineering-loop.md) to move a stop by 2 mm while preserving 56 mm of travel.

```sh
target/release/feta cad rebuild examples/cad/parametric-pulley.json --set port_count=8 -o out/pulley
target/release/feta engineer examples/cad/solved-slide.json examples/cad/slide-repair.json -o out/slide
```

## Mount and wire a circuit board

The [Beacon walkthrough](docs/electronics.md) builds a board, solves [assembly constraints](docs/assembly.md), checks [M3 clearance](docs/tolerance.md) and routes two leads. Each command reads the previous stage's `scene.json`.

```sh
E=examples/electronics
target/release/feta electronics "$E/board.json" --scene "$E/base.json" -o out/board
target/release/feta assembly out/board/scene.json "$E/assembly.json" -o out/mounted
target/release/feta tolerance out/mounted/scene.json "$E/tolerance.json" -o out/fit
target/release/feta wiring "$E/wiring.json" --scene out/fit/scene.json -o out/wired
```

Trace nets in `out/board/board.html` and inspect `out/wired/model.glb`. See [KiCad exchange](docs/kicad.md) and [PCB checks](docs/pcb-checks.md) for board design.

## Route wires and connectors

Try a [two-wire lead](examples/wiring/lead.json) or a [branched harness](docs/wiring.md). See [automatic routing](docs/autorouting.md), [trays](docs/trays.md) and [sleeves](docs/sleeves.md).

```sh
target/release/feta wiring check examples/wiring/sensor-harness.json
target/release/feta wiring examples/wiring/sensor-harness.json -o out/harness
```

Review pin assignments in `out/harness/wiring.html`, check warnings and verify connector dimensions against the actual parts. The bundle includes the scene, GLB, SVG diagram, bill of materials and wire cut list.

## Prepare a 3D print

Try the [calibration models](docs/print-calibration.md) or use your own scene, STL, 3MF, OBJ, static GLB, STEP or IGES file.

```sh
target/release/feta print estimate examples/printing/calibration/cube.json --material petg
target/release/feta print prepare examples/printing/calibration/pins.json --copies 4 -o out/pin-plate
```

Check `out/pin-plate/report.json` and step through `layers.html` before using the Z-up 3MF or STL. With [PrusaSlicer](docs/printing.md#slice-locally), `print slice` adds G-code or SL1 masks. Verify the [printer profile](docs/printing.md) and inspect the job before use. Feta never sends jobs to a printer.

## Direct a product film

[![Ember 35 product film with close-ups of the lens, shutter and exposure dial](docs/images/gallery/ember.gif)](docs/video.md)

Turn a scene or GLB into a silent MP4 on the CPU. Preview the lens shot first, then encode all five shots with FFmpeg and libx264.

```sh
mkdir -p out
target/release/feta video examples/video/camera.json --storyboard examples/video/ember.json --frame 36 -o out/lens.png
target/release/feta video examples/video/camera.json --storyboard examples/video/ember.json -o out/ember.mp4
```

To frame shots visually, run `target/release/feta video examples/video/camera.json --director out/shots.html`. Open the [shot director](docs/video-director.md), pick a part and edit the cuts. Use **Export JSON** to save a new storyboard for the commands above.

Use `--preset orbit` for a loop or `--plan` for an editable shot list. In MCP or JSON Lines, call `plan_video` and preview cuts with `video_frame`. See [video direction](docs/video.md) for portrait formats, 4K and framing by part name.

Try the [realism pass](docs/realism.md) on the [detailed Ember camera](examples/video/ember-studio.json). Preview a close-up, match an approved reference and check the finished film for flicker.

To [plan a detour](docs/motion-paths.md), run `target/release/feta route-motion examples/motion/transfer.json examples/motion/transfer-route.json --editor -o out/transfer`. Open `out/transfer/editor.html` to follow an 11-part carrier between two guards. The output includes a checked GLB and the editable keys.

To [turn through a narrow opening](docs/motion-turns.md), run `target/release/feta route-motion examples/motion/passage.json examples/motion/passage-route.json --editor -o out/passage`. Watch a 320 mm synthesizer turn sideways to pass through a 161 mm gate. Use **Trace point** to see how a corner swings past the scanner.

To [coordinate two carriers](docs/motion-coordination.md), run `target/release/feta coordinate-motion examples/motion/junction.json examples/motion/junction-schedule.json --review -o out/junction`. Open `out/junction/review.html` and compare **Together** and **Scheduled** at 1.5 seconds.

To [lift a carriage over a stop](docs/joint-paths.md), run `target/release/feta route-joints examples/motion/scene.json examples/motion/stop-detour.json --review -o out/stop`. Open `out/stop/review.html` and switch from **Original** to **Alternative**. Try the [Reach 04 transfer](docs/joint-paths.md#carry-a-crate-over-a-barrier) for a driven wrist and three moving controls.

To [turn a camera around the front of its lens](docs/inverse-kinematics.md#control-orientation), run `target/release/feta solve-motion examples/video/camera.json examples/motion/ember-pose.json --review -o out/lens`. Compare position and angle errors in `review.html` or film the animation with the [four-shot storyboard](examples/motion/ember-pose-film.json).

To [solve joint angles from a path](docs/inverse-kinematics.md), run `target/release/feta solve-motion examples/motion/reach.json examples/motion/reach-ik.json --review -o out/inspection`. Open `review.html` to compare the crate’s original arc with its new level pass.

To [reserve room for a robot arm](docs/motion-envelope.md), run `target/release/feta motion-envelope examples/motion/reach.json examples/motion/reach-motion.json --cell 0.02 --margin 0.005 --part 'Tool *' -o out/reach`. Open `out/reach/review.html` to see where the gripper and crate travel. Use `out/reach/scene.json` as an obstacle in another layout.

To [plan acceleration and braking](docs/motion-ramps.md), run `target/release/feta coordinate-motion examples/motion/express.json examples/motion/express-schedule.json --review -o out/express`. Open `out/express/review.html` and drag a speed curve to see the carriers brake and cross.

To [time two counter-rotating carriers](docs/motion-rotors.md), run `target/release/feta coordinate-motion examples/motion/carousel.json examples/motion/carousel-schedule.json --review -o out/carousel`. Open `out/carousel/review.html` and use **Jump to waypoint** to compare their arrival times.

To [see why a move fails](docs/motion-review.md), run `target/release/feta review-motion examples/motion/passage.json examples/motion/passage-blocked.json --compare examples/motion/passage-clear.json --substeps 2 -o out/review`. Open `out/review/review.html` and switch from **Original** to **Alternative** to inspect the scanner gap.

To animate the model itself, run `target/release/feta animate examples/motion/deck.json examples/motion/deck-motion.json --editor out/deck.html`. Open the [motion editor](docs/motion-editor.md) to switch the record player to 45 RPM, then export the motion plan for native checks and rendering. Omit the plan to start with a static scene or GLB.

To [film moving parts](docs/animated-films.md), pass `--motion PLAN.json` alongside the storyboard or use `--play` on an animated Feta GLB. The Ember example separates the lens, follows it back into place and turns the exposure dial.

## Watch the team work

[![The Studio timeline shows the modelers’ contributions, a rejected assembly and its repair.](docs/images/gallery/live.gif)](docs/live.md)

Open the [Studio project](#give-a-team-a-brief) on a desktop GPU. Inspect a failed measurement and compare the repair. The optional last command uses FFmpeg to save a ten-second [Swarm replay](docs/live.md#watch-a-swarm-replay).

```sh
cargo build --release --locked --features live
target/release/feta live out/nautilus
target/release/feta live out/nautilus --swarm --movie out/nautilus.mp4
```

For a new build add `--live` to Studio. [Generation modes](docs/quality.md) control drafts, repairs and comparisons. The default build supports [headless inspection](docs/live.md#work-without-a-display).

## Replay the motorcycle

Replay the [Meridian 650](benchmarks/meridian-650/swarm/) from the opening animation on a [desktop GPU](docs/gpu.md). The four modelers worked from [one brief](benchmarks/meridian-650/brief.txt). The replay uses saved geometry and requires no AI account.

```sh
cargo run --release --locked --features live --bin feta -- live benchmarks/meridian-650/swarm --swarm
```

Drag to orbit, press **Space** to pause or scrub the timeline. Animated cursors show which modeler built each part.

## Render the bike in 4K

<p align="center">
  <a href="benchmarks/meridian-650/heritage/"><img src="docs/images/gallery/heritage.gif" width="720" alt="The [Heritage scrambler](benchmarks/meridian-650/heritage/) has **509 parts and 37 geometry checks**. This [Rust example](examples/heritage.rs) runs on CPU without an AI account.

```sh
cargo run --release --locked --example heritage
```

Open **`out/heritage/heritage.png`** for the 3840 × 2160 render. The folder includes `model.glb`, `scene.json` and `audit.json`. To rerun, append `-- out/another-bike` with a fresh name.

For [4K output](docs/rendering.md#render-in-4k) use `--4k` with `render` or `preview`, or pass `{"resolution":"4k"}` to MCP `preview`. For a [transparent PNG](docs/rendering.md#transparent-and-solid-backgrounds) use `--transparent`. Add `--keep-shadow` for a CPU studio ground shadow.

```sh
target/release/feta render out/heritage/model.glb --transparent --size 1600x1000 -o out/bike.png
```

## Take the bike further

[Infer a rig](docs/mechanics.md) from the static GLB or [animate](docs/motion.md) the exploded view with a known plan. Inspect `out/rolling/proposal.json` before relying on inferred joints.

```sh
target/release/feta understand out/heritage/model.glb -o out/rolling
target/release/feta animate out/heritage/scene.json \
  benchmarks/meridian-650/heritage/explode.json -o out/exploded
```

Open each `model.glb` in a viewer with meshopt support. To compare design revisions, [replay the scrambler conversion](benchmarks/meridian-650/scrambler/) and inspect the [branch history](docs/model-history.md).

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

## Working on Feta

- **Commands** enter [`src/main.rs`](src/main.rs). MCP and JSON Lines share [protocol handling](src/protocol/), [operations](src/operations/) and [session state](src/session/).
- **Geometry** starts in [`src/model/`](src/model/). See the [source map](CONTRIBUTING.md#find-the-implementation) for CAD, rendering, export and Studio.
- **Tests** live beside the Rust code and in [`tests/`](tests/). Run `cargo fmt --all -- --check` and the [checks for your change](CONTRIBUTING.md#verify-a-change). Keep generated projects under `out/`.

## Reference

- **Agents** — [Skills](.agents/skills/) · [Offline tool catalogue](docs/agent-toolkit.md#browse-the-catalogue-offline) · [Examples](examples/agents/) · [Benchmarks](docs/coordination-tools.md)
- **Engineering** — [Parameters](docs/parameters.md) · [Calibrated images](docs/vision-tools.md) · [Production](docs/production-tools.md) · [Prototype feedback](docs/feedback-tools.md)
- **Delivery** — [GPU previews](docs/gpu.md) · [Export formats and LODs](docs/exports.md) · [Export benchmark](benchmarks/meridian-650/)

Build from source for these features. The [v0.1.0 binaries](https://github.com/ollybarrow/feta/releases/tag/v0.1.0) predate Studio and Packed exports.

[Contributing](CONTRIBUTING.md) · [MIT license](LICENSE) · [Third-party notices](THIRD_PARTY.md)
