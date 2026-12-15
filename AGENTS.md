# Making a model with Feta

## Start each new chat

Check for a newer Feta version on GitHub once at the start of each new conversation in this project. Use the session hook result or a fresh MCP initialization result if supplied. Otherwise call the MCP `check_update` tool or run `feta check-update`. From any directory in a Git checkout, run `sh "$(git rev-parse --show-toplevel)/scripts/chat-start.sh"` if the CLI is missing. If an update is available, mention the version and link. A different commit alone does not establish that an upgrade is available. Continue offline on failure. Respect `FETA_UPDATE_CHECK=0` and skip this check for Feta worker subprocesses. Never pull or install an update without a user request.

## Model workflow

Start with the [first-model walkthrough](docs/first-model.md). Use the user's brief to author an original scene. Use meters, Y up and a stable name for each part.

- **Local shell** — Build this checkout with `cargo build --release --locked` and use `target/release/feta`. Consult `feta schema`. Save the editable JSON, run `feta preview scene.json -o preview.png`, inspect the image, and export with `feta build scene.json -o model.glb`. For translucent parts, render the exported GLB with `feta render model.glb -o views`. Use the full path to the executable when it is outside your PATH.
- **MCP** — Keep one `feta mcp` connection open. Use `load` or `put` to create geometry, `preview` to see it, and `edit` to revise it. Call `export` with `{"format":"glb"}` to receive the file in the tool response. Use `{"format":"json"}` for the editable scene. [Client-side file retrieval](docs/agent-interfaces.md#mcp)

Use **Packed** by default. Plain `feta build`, native Studio, team assembly and GLB exports from MCP and JSON Lines retain full surface detail with meshopt compression and quantized attributes. Keep the editable scene. For clients without extension support or for input to `optimize`, use `feta build scene.json --standard -o standard.glb` or `{"format":"glb","standard":true}`. Explicit Studio `--blender` projects use Standard. Only simplify or request smaller LODs when the task calls for them. Run [the motorcycle export benchmark](benchmarks/meridian-650/) to verify the approved Packed output from a fresh clone.

For a [transparent PNG](docs/rendering.md#transparent-and-solid-backgrounds), use `feta render model.glb --transparent -o cutout.png` or pass `{"transparent":true}` to `preview`. Add `--keep-shadow` for a CPU studio ground shadow. Use `--background '#151F34'` for a solid sRGB backdrop.

Hand the user the GLB, editable scene and preview from the same revision. In a remote host, decode the returned artifact bytes and attach them through the host's file interface.

For a finished multi-part model from a brief and images, use native `feta studio`. If assemblies can be modeled independently, use `feta studio "brief" --parallel 3 -o NEW_DIR` with 2–4 modelers. Each finishes its own assembly. Rebuild the accepted revision from `source/scene.json` to include any joint repairs. Review the surveyor’s evidence in `measurements.json`. The same plan applies to every round. Run `feta audit model.glb measurements.json` to repeat the measurement checks locally. Inspect the support sheet and visible connections as well as the full object.

For a [generation budget](docs/quality.md), choose a mode and set `--max-calls` and `--max-seconds`. Read the final `status.json` for acceptance, winner and stop reason. Use [`feta live PROJECT --json`](docs/live.md) to inspect progress without a display or additional agent calls.

For [automatic delivery budgets](docs/exports.md#export-automatically-against-two-budgets), run `feta lod source/scene.json --triangles 99999 --bytes 999999 --levels 2 --audit measurements.json -o NEW_DIR`. Replace the inclusive limits and number of levels with the requested targets. Keep the master unchanged and inspect every delivered level. Disclose visible losses, failed contacts and the required decoder.

For a [smaller model](docs/exports.md#make-a-smaller-glb) with manual control, use `feta simplify` on a copy of the editable scene for fewer triangles and `feta optimize` on a Standard GLB for cleanup. Add `--meshopt` to pack a second copy for compatible viewers. Report both triangle counts and byte sizes. Audit and inspect the delivery files, including any close-ups and part contacts.

## Set materials and lighting

For the motorcycle in the opening README animation, follow the [Swarm Replay guide](benchmarks/meridian-650/swarm/). The 507-part touring bike is in `benchmarks/meridian-650/swarm/source/scene.json`. Use the accompanying measurement plan for its 24 checks. Describe the animated cursors as a replay of component ownership.

For the 4K scrambler, follow the [Heritage replay](benchmarks/meridian-650/heritage/) from a fresh checkout. Run `cargo run --release --locked --example heritage` and return the 4K PNG, Packed GLB, editable scene and audit from `out/heritage/`.

Use [named materials and detail strengths](docs/materials.md) for repeatable finishes. Keep the editable recipe. Check the Packed GLB with `feta render model.glb --studio -o test.png` or send `preview` with `{"studio":true}` in MCP. For a final image use [studio rendering](docs/rendering.md) with `--photoreal --4k`. Use an explicit camera and preserve the HDR file when lighting must be reproducible. Keep inspection views for measurements and silhouette comparisons.

## Recover a supplied mesh

When the brief calls for editing a static GLB, OBJ or STL, use [reverse engineering](docs/reverse.md). Run `feta reverse INPUT -o NEW_DIR`. Inspect `report.json` to distinguish native fits from retained meshes. Select controls by part and inferred group. Apply a small override to `parameters.json` with `feta parametric` against `snapshot.json`. Rebuild the edited snapshot and compare affected and protected geometry. Report sampled precision and assumptions about units. Keep an untouched copy of the input.

## Edit an existing design

Keep a native scene and use [model history](docs/model-history.md) for variants. Start a branch per agent from one revision. Group named parts by function, record parent assemblies, and lock any geometry that must stay fixed. Use `feta show` and `feta diff` to review precisely what changed. Every `feta edit` batch needs the correct branch base revision. If it is stale, inspect the intervening changes before retrying. Export the accepted branch, render its GLB and repeat applicable measurements. Include the project directory or a snapshot when handing off semantic groups. In MCP and JSON Lines, use `history` with `action: "checkout"` to load a revision into the live session before exporting.

## Animate a design

For a static file, try `feta understand model.glb -o NEW_DIR` first. Review the [assembly evidence](docs/mechanics.md), warnings and proposed joints. If `recognized` is false, keep it static or author a plan from verified information. For a disconnected single mesh, try `--split`. Replay accepted motion against the generated `source.glb` because node handles may have changed. Treat the inferred ranges as demonstration settings.

Keep the original scene or semantic snapshot. Bind [dimensions](docs/parameters.md) and [motion](docs/motion.md) in a separate plan. Identify moving islands, pivots and attachment points from the actual geometry. Use nested joints and disjoint part selections. Include travel, attachment, clearance and loop checks appropriate to the brief. Run `feta animate snapshot.json plan.json --repair -o NEW_DIR`. Inspect the attempts in `report.json` and use `feta pose NEW_DIR/model.glb --time SECONDS -o pose.glb` to render extreme poses. Deliver the accepted GLB, original source, effective motion plan and report. Disclose sampled checks and any unresolved motion issues.

## Reusable modeling skills

For multi-component builds, use [feta-team-build](.agents/skills/feta-team-build/SKILL.md). For silhouette or likeness corrections against an image, use [feta-reference-fit](.agents/skills/feta-reference-fit/SKILL.md). For physically based materials, packaging and viewer verification, use [feta-glb-delivery](.agents/skills/feta-glb-delivery/SKILL.md).
